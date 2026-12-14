//! Kontrolní obrazec pro ověření řezání na skutečné sestavě:
//! `awp-probe layout | cargo xtask testovaci-obrazec <výstup.png>`.
//!
//! Obrazec je vykreslený ve fyzických milimetrech podle rozložení displejů: mřížka po 1, 5
//! a 10 cm s popisky souřadnic v cm na kříženích po 10 cm, úhlopříčky a kružnice po 5 cm,
//! rámeček 4 mm uvnitř každého displeje a barevný přechod pozadí zleva doprava. Při správném řezání sedí rámečky na okrajích obrazovek
//! a čáry pokračují přes hrany bez posunu a skoku v měřítku.

use std::io::IsTerminal;
use std::path::Path;

use anyhow::{Context, Result, bail};
use awp_core::layout::RectMm;
use image::{Rgb, RgbImage};
use serde::Deserialize;

/// Barvy rámečků displejů v pořadí rozložení (dál se opakují).
pub const FRAME_COLORS: [[u8; 3]; 6] = [
    [255, 60, 60],
    [60, 220, 60],
    [230, 60, 230],
    [255, 140, 0],
    [60, 140, 255],
    [255, 255, 0],
];

/// Šířka rámečku uvnitř displeje v mm.
const FRAME_MM: f64 = 4.0;

/// Barva popisků souřadnic.
pub const LABEL_COLOR: [u8; 3] = [255, 255, 255];

/// Odsazení popisku od křížení čar po 10 cm (vpravo dolů) v mm.
pub const LABEL_OFFSET_MM: f64 = 2.0;

/// Velikost bodu písma popisků v mm (znak 3×5 bodů, rozestup 1 bod).
pub const LABEL_DOT_MM: f64 = 1.2;

/// Písmo 3×5 pro číslice a čárku; každý řádek je 3 bity zleva doprava.
fn glyph(c: char) -> [u8; 5] {
    match c {
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b001, 0b001, 0b001],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        ',' => [0b000, 0b000, 0b000, 0b010, 0b100],
        _ => [0; 5],
    }
}

/// Bod (`x`, `y`) v mm leží v popisku souřadnic nejbližšího křížení vlevo nahoře:
/// „x,y“ v cm od levého horního rohu plochy.
fn in_label(x: f64, y: f64) -> bool {
    let (cell_x, cell_y) = ((x / 100.0).floor(), (y / 100.0).floor());
    let dx = (x - cell_x * 100.0 - LABEL_OFFSET_MM) / LABEL_DOT_MM;
    let dy = (y - cell_y * 100.0 - LABEL_OFFSET_MM) / LABEL_DOT_MM;
    if !(0.0..5.0).contains(&dy) || dx < 0.0 {
        return false;
    }
    let text = format!("{},{}", cell_x as i64 * 10, cell_y as i64 * 10);
    let (char_index, col) = ((dx / 4.0) as usize, (dx % 4.0) as u32);
    let Some(c) = text.chars().nth(char_index) else {
        return false;
    };
    col < 3 && glyph(c)[dy as usize] & (0b100 >> col) != 0
}

/// Nejvíc pixelů výstupu (zhruba 900 MB v paměti).
const MAX_PIXELS: f64 = 300e6;

#[derive(Deserialize)]
struct ProbeLayout {
    layout: Vec<LayoutDisplay>,
}

/// Displej ve výstupu `awp-probe layout`: název a obdélník v mm.
#[derive(Debug, Clone, Deserialize)]
pub struct LayoutDisplay {
    pub name: String,
    pub rect: RectMm,
}

/// Načte displeje z výstupu `awp-probe layout`.
pub fn parse_layout(json: &str) -> Result<Vec<LayoutDisplay>> {
    let parsed: ProbeLayout =
        serde_json::from_str(json).context("vstup není výstup `awp-probe layout`")?;
    if parsed.layout.is_empty() {
        bail!("rozložení neobsahuje žádný displej");
    }
    let valid = |r: &RectMm| {
        [r.x, r.y, r.width, r.height].iter().all(|v| v.is_finite())
            && r.width > 0.0
            && r.height > 0.0
    };
    if !parsed.layout.iter().all(|d| valid(&d.rect)) {
        bail!("rozložení obsahuje neplatný obdélník displeje");
    }
    Ok(parsed.layout)
}

/// Rozměr obrazce v pixelech; chyba pro nulový nebo příliš velký obrazec.
pub fn dimensions(rects: &[RectMm], px_per_mm: f64) -> Result<(u32, u32)> {
    if !(px_per_mm.is_finite() && px_per_mm > 0.0) {
        bail!("hustota musí být kladné číslo");
    }
    let (_, _, ow, oh) = outline(rects);
    let (w, h) = ((ow * px_per_mm).round(), (oh * px_per_mm).round());
    if w < 1.0 || h < 1.0 {
        bail!("obrazec by měl nulový rozměr, zvyš --px-na-mm");
    }
    if w * h > MAX_PIXELS {
        bail!("obrazec by byl příliš velký ({w}×{h} px), sniž --px-na-mm");
    }
    Ok((w as u32, h as u32))
}

/// Obrys všech displejů (x, y, šířka, výška) v mm.
fn outline(rects: &[RectMm]) -> (f64, f64, f64, f64) {
    let left = rects.iter().map(|r| r.x).fold(f64::MAX, f64::min);
    let top = rects.iter().map(|r| r.y).fold(f64::MAX, f64::min);
    let right = rects.iter().map(|r| r.x + r.width).fold(f64::MIN, f64::max);
    let bottom = rects
        .iter()
        .map(|r| r.y + r.height)
        .fold(f64::MIN, f64::max);
    (left, top, right - left, bottom - top)
}

/// `v` leží do `half_width` od násobku `step`.
fn near(v: f64, step: f64, half_width: f64) -> bool {
    let m = v.rem_euclid(step);
    m < half_width || step - m < half_width
}

/// Tmavá barva s odstínem `h` (0–1).
fn hue(h: f64, v: f64) -> [u8; 3] {
    let h = h.rem_euclid(1.0) * 6.0;
    let x = 1.0 - ((h % 2.0) - 1.0).abs();
    let (r, g, b) = match h as u32 {
        0 => (1.0, x, 0.0),
        1 => (x, 1.0, 0.0),
        2 => (0.0, 1.0, x),
        3 => (0.0, x, 1.0),
        4 => (x, 0.0, 1.0),
        _ => (1.0, 0.0, x),
    };
    let byte = |c: f64| (c * v * 255.0) as u8;
    [byte(r), byte(g), byte(b)]
}

/// Obrazec pro rozložení; rozměr = obrys displejů × `px_per_mm` (viz `dimensions`).
pub fn render(rects: &[RectMm], px_per_mm: f64) -> RgbImage {
    let (ox, oy, ow, oh) = outline(rects);
    let (width, height) = dimensions(rects, px_per_mm).unwrap_or((0, 0));
    let (cx, cy) = (ow / 2.0, oh / 2.0);
    let diag = std::f64::consts::SQRT_2;
    RgbImage::from_fn(width, height, |px, py| {
        let x = (f64::from(px) + 0.5) / px_per_mm;
        let y = (f64::from(py) + 0.5) / px_per_mm;
        for (i, r) in rects.iter().enumerate() {
            let (rx, ry) = (r.x - ox, r.y - oy);
            let inside = x >= rx && x < rx + r.width && y >= ry && y < ry + r.height;
            let edge = (x - rx)
                .min(rx + r.width - x)
                .min(y - ry)
                .min(ry + r.height - y);
            if inside && edge < FRAME_MM {
                return Rgb(FRAME_COLORS[i % FRAME_COLORS.len()]);
            }
        }
        if in_label(x, y) {
            return Rgb(LABEL_COLOR);
        }
        let dist = (x - cx).hypot(y - cy);
        if dist > 1.0 && near(dist, 50.0, 0.45) {
            return Rgb([0, 230, 255]);
        }
        if near((x + y) / diag, 50.0 / diag, 0.35) || near((x - y) / diag, 50.0 / diag, 0.35) {
            return Rgb([255, 210, 0]);
        }
        if near(x, 100.0, 0.7) || near(y, 100.0, 0.7) {
            return Rgb([255, 255, 255]);
        }
        if near(x, 50.0, 0.45) || near(y, 50.0, 0.45) {
            return Rgb([200, 200, 200]);
        }
        if near(x, 10.0, 0.2) || near(y, 10.0, 0.2) {
            return Rgb([120, 120, 120]);
        }
        Rgb(hue(x / ow * 0.8, 0.22))
    })
}

/// `cargo xtask testovaci-obrazec`: rozložení ze stdin, obrazec do `output` (PNG).
pub fn run(output: &Path, px_per_mm: f64) -> Result<()> {
    if std::io::stdin().is_terminal() {
        bail!(
            "rozložení čtu ze vstupu: awp-probe layout | cargo xtask testovaci-obrazec <výstup.png>"
        );
    }
    let mut json = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut json)
        .context("nejde číst standardní vstup")?;
    let displays = parse_layout(&json)?;
    let rects: Vec<RectMm> = displays.iter().map(|d| d.rect).collect();
    let (width, height) = dimensions(&rects, px_per_mm)?;
    let img = render(&rects, px_per_mm);
    img.save(output)
        .with_context(|| format!("nejde uložit {}", output.display()))?;
    println!(
        "{}: {width}×{height} px, {px_per_mm} px/mm",
        output.display()
    );
    let names = ["červený", "zelený", "fialový", "oranžový", "modrý", "žlutý"];
    for (i, d) in displays.iter().enumerate() {
        println!("  {}: rámeček {}", d.name, names[i % names.len()]);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROBE_JSON: &str = r#"{
      "adjacency": [],
      "layout": [
        {"name": "Notebook", "rect": {"height": 195.6, "width": 301.2, "x": 383.1, "y": 298.9}, "system_id": 1},
        {"name": "Dell L", "rect": {"height": 298.9, "width": 531.4, "x": 0.0, "y": 0.0}, "system_id": 2},
        {"name": "Dell R", "rect": {"height": 298.9, "width": 531.4, "x": 531.4, "y": 0.0}, "system_id": 3}
      ]
    }"#;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> RectMm {
        RectMm {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn parses_probe_layout_json() {
        let rects = parse_layout(PROBE_JSON).unwrap();
        assert_eq!(rects.len(), 3);
        assert_eq!(rects[0].rect, rect(383.1, 298.9, 301.2, 195.6));
        assert_eq!(rects[2].rect, rect(531.4, 0.0, 531.4, 298.9));
    }

    #[test]
    fn invalid_layout_json_is_error() {
        assert!(parse_layout("nesmysl").is_err());
        assert!(parse_layout(r#"{"layout": []}"#).is_err());
    }

    fn two() -> Vec<RectMm> {
        vec![rect(0.0, 0.0, 100.0, 50.0), rect(100.0, 0.0, 100.0, 50.0)]
    }

    #[test]
    fn parses_display_names() {
        let names: Vec<_> = parse_layout(PROBE_JSON)
            .unwrap()
            .into_iter()
            .map(|d| d.name)
            .collect();
        assert_eq!(names, ["Notebook", "Dell L", "Dell R"]);
    }

    #[test]
    fn degenerate_size_is_error() {
        let tiny = [rect(0.0, 0.0, 0.01, 0.01)];
        assert!(dimensions(&tiny, 10.5).is_err());
    }

    #[test]
    fn oversized_pattern_is_error() {
        let long = [rect(0.0, 0.0, 5e7, 0.05)];
        assert!(dimensions(&long, 10.5).is_err());
        assert_eq!(dimensions(&two(), 2.0).unwrap(), (400, 100));
    }

    #[test]
    fn labels_mark_grid_crossings() {
        // Křížení (100, 100) mm má popisek „10,10“ vpravo dole; první znak „1“ má horní
        // řádek 010.
        let img = render(&[rect(0.0, 0.0, 300.0, 200.0)], 2.0);
        let at = |x: f64, y: f64| img.get_pixel((x * 2.0) as u32, (y * 2.0) as u32).0;
        assert_eq!(
            at(
                100.0 + LABEL_OFFSET_MM + 1.5 * LABEL_DOT_MM,
                100.0 + LABEL_OFFSET_MM + 0.5 * LABEL_DOT_MM
            ),
            LABEL_COLOR
        );
        assert_ne!(
            at(
                100.0 + LABEL_OFFSET_MM + 0.5 * LABEL_DOT_MM,
                100.0 + LABEL_OFFSET_MM + 0.5 * LABEL_DOT_MM
            ),
            LABEL_COLOR
        );
    }

    #[test]
    fn image_covers_layout_outline() {
        assert_eq!(render(&two(), 2.0).dimensions(), (400, 100));
    }

    #[test]
    fn frame_marks_display_edges() {
        let img = render(&two(), 2.0);
        assert_eq!(img.get_pixel(2, 50).0, FRAME_COLORS[0]);
        assert_eq!(img.get_pixel(202, 50).0, FRAME_COLORS[1]);
    }
}
