//! Kontrolní obrazec pro ověření řezání na skutečné sestavě:
//! `awp-probe layout | cargo xtask testovaci-obrazec <výstup.png>`.
//!
//! Obrazec je vykreslený ve fyzických milimetrech podle rozložení displejů: mřížka po 1, 5
//! a 10 cm, úhlopříčky a kružnice po 5 cm, rámeček 4 mm uvnitř každého displeje a barevný
//! přechod pozadí zleva doprava. Při správném řezání sedí rámečky na okrajích obrazovek
//! a čáry pokračují přes hrany bez posunu a skoku v měřítku.

use std::path::Path;

use anyhow::{Context, Result, bail};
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

/// Nejvíc pixelů výstupu (zhruba 900 MB v paměti).
const MAX_PIXELS: f64 = 300e6;

/// Obdélník displeje ve výstupu `awp-probe layout` (mm).
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct LayoutRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Deserialize)]
struct ProbeLayout {
    layout: Vec<ProbeDisplay>,
}

#[derive(Deserialize)]
struct ProbeDisplay {
    rect: LayoutRect,
}

/// Načte obdélníky displejů z výstupu `awp-probe layout`.
pub fn parse_layout(json: &str) -> Result<Vec<LayoutRect>> {
    let parsed: ProbeLayout =
        serde_json::from_str(json).context("vstup není výstup `awp-probe layout`")?;
    let rects: Vec<LayoutRect> = parsed.layout.into_iter().map(|d| d.rect).collect();
    if rects.is_empty() {
        bail!("rozložení neobsahuje žádný displej");
    }
    let valid = |r: &LayoutRect| {
        [r.x, r.y, r.width, r.height].iter().all(|v| v.is_finite())
            && r.width > 0.0
            && r.height > 0.0
    };
    if !rects.iter().all(valid) {
        bail!("rozložení obsahuje neplatný obdélník displeje");
    }
    Ok(rects)
}

/// Obrys všech displejů (x, y, šířka, výška) v mm.
fn outline(rects: &[LayoutRect]) -> (f64, f64, f64, f64) {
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

/// Obrazec pro rozložení; rozměr = obrys displejů × `px_per_mm`.
pub fn render(rects: &[LayoutRect], px_per_mm: f64) -> RgbImage {
    let (ox, oy, ow, oh) = outline(rects);
    let width = (ow * px_per_mm).round() as u32;
    let height = (oh * px_per_mm).round() as u32;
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
    if !(px_per_mm.is_finite() && px_per_mm > 0.0) {
        bail!("hustota musí být kladné číslo");
    }
    let mut json = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut json)
        .context("nejde číst standardní vstup")?;
    let rects = parse_layout(&json)?;
    let (_, _, ow, oh) = outline(&rects);
    if ow * oh * px_per_mm * px_per_mm > MAX_PIXELS {
        bail!("obrazec by byl příliš velký, sniž --px-na-mm");
    }
    let img = render(&rects, px_per_mm);
    img.save(output)
        .with_context(|| format!("nejde uložit {}", output.display()))?;
    println!(
        "{}: {}×{} px, {px_per_mm} px/mm",
        output.display(),
        img.width(),
        img.height()
    );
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

    fn rect(x: f64, y: f64, width: f64, height: f64) -> LayoutRect {
        LayoutRect {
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
        assert_eq!(rects[0], rect(383.1, 298.9, 301.2, 195.6));
        assert_eq!(rects[2], rect(531.4, 0.0, 531.4, 298.9));
    }

    #[test]
    fn invalid_layout_json_is_error() {
        assert!(parse_layout("nesmysl").is_err());
        assert!(parse_layout(r#"{"layout": []}"#).is_err());
    }

    fn two() -> Vec<LayoutRect> {
        vec![rect(0.0, 0.0, 100.0, 50.0), rect(100.0, 0.0, 100.0, 50.0)]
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
