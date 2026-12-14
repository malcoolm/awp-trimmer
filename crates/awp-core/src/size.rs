//! Fyzická velikost displeje v mm. Velikost hlášená monitorem (EDID) bývá nulová nebo
//! nesmyslná; pak se odhadne z pixelů typickou hustotou. Úhlopříčka zadaná uživatelem má
//! vždy přednost.

use crate::display::{Display, SizeMm};

const MM_PER_INCH: f64 = 25.4;
/// Typická hustota vestavěného displeje (Retina) a externího monitoru.
const BUILTIN_PPI: f64 = 220.0;
const EXTERNAL_PPI: f64 = 110.0;
/// Rozsah úhlopříček, které ještě dávají smysl.
const MIN_DIAGONAL_IN: f64 = 7.0;
const MAX_DIAGONAL_IN: f64 = 100.0;
/// Nejvyšší povolená odchylka poměru stran hlášené velikosti od poměru pixelů.
const MAX_ASPECT_DEVIATION: f64 = 0.1;

/// Fyzická velikost displeje v mm v zobrazené orientaci. `diagonal_in` (úhlopříčka
/// zadaná uživatelem, platí jen v rozsahu 7–100") má přednost; jinak hlášená velikost, když dává smysl; jinak odhad.
pub fn display_size_mm(display: &Display, diagonal_in: Option<f64>) -> SizeMm {
    // Nativní pixely panelu, aby odhad ani kontrola poměru stran nezávisely na režimu.
    let px = display.native_pixels.unwrap_or(display.pixel_size);
    let px_w = f64::from(px.width);
    let px_h = f64::from(px.height);
    let px_diagonal = px_w.hypot(px_h);

    if let Some(diagonal) = diagonal_in.filter(|d| (MIN_DIAGONAL_IN..=MAX_DIAGONAL_IN).contains(d))
        && px_diagonal > 0.0
    {
        let mm = diagonal * MM_PER_INCH / px_diagonal;
        return SizeMm {
            width: px_w * mm,
            height: px_h * mm,
        };
    }

    if let Some(reported) = display.physical_mm.filter(|mm| is_sane(*mm, px_w, px_h)) {
        // EDID udává rozměry zaokrouhleně, poměr stran se od poměru pixelů liší o zhruba
        // 1 %. Panely mají čtvercové pixely, proto se zachová úhlopříčka a poměr stran se
        // vezme z pixelů: obrázek v rozlišení displeje pak padne pixel na pixel.
        if px_diagonal > 0.0 {
            let mm = reported.width.hypot(reported.height) / px_diagonal;
            return SizeMm {
                width: px_w * mm,
                height: px_h * mm,
            };
        }
        return reported;
    }

    let ppi = if display.builtin {
        BUILTIN_PPI
    } else {
        EXTERNAL_PPI
    };
    SizeMm {
        width: px_w / ppi * MM_PER_INCH,
        height: px_h / ppi * MM_PER_INCH,
    }
}

/// Hlášená velikost dává smysl: kladná, rozumná úhlopříčka a poměr stran jako pixely
/// (při nulových pixelech se poměr neověřuje).
fn is_sane(mm: SizeMm, px_w: f64, px_h: f64) -> bool {
    if !(mm.width > 0.0 && mm.height > 0.0 && mm.width.is_finite() && mm.height.is_finite()) {
        return false;
    }
    let diagonal_in = mm.width.hypot(mm.height) / MM_PER_INCH;
    if !(MIN_DIAGONAL_IN..=MAX_DIAGONAL_IN).contains(&diagonal_in) {
        return false;
    }
    if px_w <= 0.0 || px_h <= 0.0 {
        return true;
    }
    let ratio = (mm.width / mm.height) / (px_w / px_h);
    (ratio - 1.0).abs() <= MAX_ASPECT_DEVIATION
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{Display, DisplayIdentity, PixelSize, PointRect, Rotation, SizeMm};

    fn ext(px_w: u32, px_h: u32, mm: Option<(f64, f64)>, builtin: bool) -> Display {
        Display {
            system_id: 1,
            identity: DisplayIdentity {
                vendor: 1,
                model: 1,
                serial: 1,
            },
            name: "Displej".into(),
            builtin,
            pixel_size: PixelSize {
                width: px_w,
                height: px_h,
            },
            native_pixels: None,
            frame: PointRect {
                x: 0.0,
                y: 0.0,
                width: f64::from(px_w),
                height: f64::from(px_h),
            },
            rotation: Rotation::R0,
            physical_mm: mm.map(|(width, height)| SizeMm { width, height }),
            mirror_of: None,
        }
    }

    fn assert_mm(actual: SizeMm, width: f64, height: f64) {
        assert!(
            (actual.width - width).abs() < 0.01 && (actual.height - height).abs() < 0.01,
            "očekáváno {width}×{height}, je {}×{}",
            actual.width,
            actual.height
        );
    }

    #[test]
    fn sane_reported_size_keeps_diagonal_with_square_pixels() {
        let d = ext(1920, 1080, Some((530.087, 301.451)), false);
        assert_mm(display_size_mm(&d, None), 531.493_118, 298.964_879);
    }

    #[test]
    fn missing_size_is_estimated_at_110_ppi() {
        assert_mm(
            display_size_mm(&ext(1920, 1080, None, false), None),
            443.345,
            249.382,
        );
    }

    #[test]
    fn builtin_size_is_estimated_at_220_ppi() {
        assert_mm(
            display_size_mm(&ext(3024, 1964, None, true), None),
            349.135,
            226.753,
        );
    }

    #[test]
    fn size_with_wrong_aspect_is_estimated() {
        let d = ext(1920, 1080, Some((300.0, 300.0)), false);
        assert_mm(display_size_mm(&d, None), 443.345, 249.382);
    }

    #[test]
    fn size_with_absurd_diagonal_is_estimated() {
        let d = ext(1920, 1080, Some((30.0, 16.9)), false);
        assert_mm(display_size_mm(&d, None), 443.345, 249.382);
    }

    #[test]
    fn diagonal_override_wins() {
        let d = ext(1920, 1080, Some((530.0, 301.0)), false);
        assert_mm(display_size_mm(&d, Some(24.0)), 531.312, 298.863);
    }

    #[test]
    fn diagonal_override_out_of_range_is_ignored() {
        let d = ext(1920, 1080, Some((530.087, 301.451)), false);
        assert_mm(display_size_mm(&d, Some(1e308)), 531.493_118, 298.964_879);
        assert_mm(display_size_mm(&d, Some(3.0)), 531.493_118, 298.964_879);
    }

    #[test]
    fn estimate_uses_native_pixels() {
        let mut d = ext(1920, 1080, None, false);
        d.native_pixels = Some(PixelSize {
            width: 2560,
            height: 1440,
        });
        assert_mm(display_size_mm(&d, None), 591.127, 332.509);
    }

    #[test]
    fn aspect_check_uses_native_pixels() {
        let mut d = ext(1280, 1024, Some((530.087, 301.451)), false);
        d.native_pixels = Some(PixelSize {
            width: 1920,
            height: 1080,
        });
        assert_mm(display_size_mm(&d, None), 531.493_118, 298.964_879);
    }

    #[test]
    fn diagonal_override_follows_portrait() {
        let d = ext(1080, 1920, None, false);
        assert_mm(display_size_mm(&d, Some(24.0)), 298.863, 531.312);
    }

    #[test]
    fn zero_pixels_do_not_panic() {
        let estimated = display_size_mm(&ext(0, 0, None, false), None);
        assert!(!estimated.width.is_nan() && !estimated.height.is_nan());
        assert_mm(estimated, 0.0, 0.0);
        assert_mm(
            display_size_mm(&ext(0, 0, Some((530.0, 301.0)), false), None),
            530.0,
            301.0,
        );
    }
}
