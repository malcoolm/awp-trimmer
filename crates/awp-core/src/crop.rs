//! Výřez: která část obrázku padne na oblast displejů (spec 7.4).
//!
//! Výřez je obdélník v poměrných souřadnicích obrázku (0–1), takže nezávisí na rozlišení
//! náhledu ani displejů. Mapuje se na oblast v mm (obrys souvislých displejů, nebo jeden
//! displej s vlastním pozadím). Poměr stran výřezu v pixelech obrázku je vždy roven poměru
//! stran oblasti, obraz se tedy nedeformuje, a výřez nikdy nepřesahuje obrázek, takže na
//! displejích nezůstane prázdné místo.

use serde::{Deserialize, Serialize};

use crate::display::PixelSize;

/// Nejmenší výřez jako podíl šířky i výšky obrázku (hranice zoomu).
const MIN_CROP: f64 = 0.01;

/// Výřez v poměrných souřadnicích obrázku (0–1), x doprava, y dolů.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Crop {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

const FULL: Crop = Crop {
    x: 0.0,
    y: 0.0,
    width: 1.0,
    height: 1.0,
};

/// Poměr šířky a výšky výřezu v poměrných souřadnicích; `None` pro neplatné vstupy.
fn fraction_ratio(image: PixelSize, target_aspect: f64) -> Option<f64> {
    let (w, h) = (f64::from(image.width), f64::from(image.height));
    let r = target_aspect * h / w;
    (w > 0.0 && h > 0.0 && r.is_finite() && r > 0.0).then_some(r)
}

/// Největší rozměry výřezu (šířka, výška) s poměrem `r`.
fn largest(r: f64) -> (f64, f64) {
    if r >= 1.0 { (1.0, 1.0 / r) } else { (r, 1.0) }
}

/// Co největší vystředěný výřez s poměrem stran `target_aspect` (šířka/výška oblasti v mm).
/// Pro neplatný obrázek nebo poměr celý obrázek.
pub fn default_crop(image: PixelSize, target_aspect: f64) -> Crop {
    let Some(r) = fraction_ratio(image, target_aspect) else {
        return FULL;
    };
    let (width, height) = largest(r);
    Crop {
        x: (1.0 - width) / 2.0,
        y: (1.0 - height) / 2.0,
        width,
        height,
    }
}

/// Nejbližší platný výřez: poměr stran `target_aspect` (zachová šířku, výšku dopočítá),
/// nejvýš co největší, nejméně 1 % obrázku, celý uvnitř obrázku, střed co nejblíž
/// požadovanému. Neplatný výřez (NaN, nekonečno, nekladná šířka) → `default_crop`.
pub fn clamp_crop(crop: Crop, image: PixelSize, target_aspect: f64) -> Crop {
    let Some(r) = fraction_ratio(image, target_aspect) else {
        return FULL;
    };
    let valid = [crop.x, crop.y, crop.width, crop.height]
        .iter()
        .all(|v| v.is_finite())
        && crop.width > 0.0;
    if !valid {
        return default_crop(image, target_aspect);
    }
    let (max_w, max_h) = largest(r);
    let mut width = crop.width;
    let mut height = width / r;
    let grow = (MIN_CROP / width).max(MIN_CROP / height).max(1.0);
    width *= grow;
    height *= grow;
    let shrink = (max_w / width).min(max_h / height).min(1.0);
    width *= shrink;
    height *= shrink;
    let center_x = crop.x + crop.width / 2.0;
    let center_y = crop.y + crop.height / 2.0;
    Crop {
        x: (center_x - width / 2.0).clamp(0.0, 1.0 - width),
        y: (center_y - height / 2.0).clamp(0.0, 1.0 - height),
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::PixelSize;

    const AREA_ASPECT: f64 = 1060.174 / 497.081;
    const EPS: f64 = 1e-6;

    fn px(width: u32, height: u32) -> PixelSize {
        PixelSize { width, height }
    }

    fn assert_crop(c: Crop, x: f64, y: f64, width: f64, height: f64) {
        assert!(
            (c.x - x).abs() < EPS
                && (c.y - y).abs() < EPS
                && (c.width - width).abs() < EPS
                && (c.height - height).abs() < EPS,
            "očekáváno ({x}, {y}, {width}, {height}), je {c:?}"
        );
    }

    fn aspect_px(c: Crop, image: PixelSize) -> f64 {
        (c.width * f64::from(image.width)) / (c.height * f64::from(image.height))
    }

    fn inside(c: Crop) -> bool {
        c.x >= -EPS && c.y >= -EPS && c.x + c.width <= 1.0 + EPS && c.y + c.height <= 1.0 + EPS
    }

    #[test]
    fn wide_image_default_crop_uses_full_height() {
        assert_crop(
            default_crop(px(7680, 2160), AREA_ASPECT),
            0.200_075,
            0.0,
            0.599_850,
            1.0,
        );
    }

    #[test]
    fn tall_image_default_crop_uses_full_width() {
        assert_crop(
            default_crop(px(2160, 3840), AREA_ASPECT),
            0.0,
            0.368_131,
            1.0,
            0.263_738,
        );
    }

    #[test]
    fn own_display_default_crop() {
        let c = default_crop(px(1920, 1080), 530.087 / 301.451);
        assert_crop(c, (1.0 - 0.989_129) / 2.0, 0.0, 0.989_129, 1.0);
    }

    #[test]
    fn crop_keeps_aspect_in_image_pixels() {
        for (image, aspect) in [
            (px(7680, 2160), AREA_ASPECT),
            (px(2160, 3840), AREA_ASPECT),
            (px(1920, 1080), 530.087 / 301.451),
        ] {
            let c = default_crop(image, aspect);
            assert!((aspect_px(c, image) - aspect).abs() < EPS, "{c:?}");
        }
    }

    #[test]
    fn crop_moved_out_is_pushed_back_inside() {
        let image = px(7680, 2160);
        let d = default_crop(image, AREA_ASPECT);
        let left = clamp_crop(Crop { x: -0.1, ..d }, image, AREA_ASPECT);
        assert_crop(left, 0.0, 0.0, d.width, d.height);
        let right = clamp_crop(Crop { x: 0.9, ..d }, image, AREA_ASPECT);
        assert!((right.x + right.width - 1.0).abs() < EPS, "{right:?}");
        assert!((right.width - d.width).abs() < EPS);
    }

    #[test]
    fn too_large_crop_shrinks_and_moves_inside() {
        let image = px(7680, 2160);
        let d = default_crop(image, AREA_ASPECT);
        let c = clamp_crop(
            Crop {
                x: 0.3,
                y: 0.0,
                width: 1.5,
                height: 1.0,
            },
            image,
            AREA_ASPECT,
        );
        assert!((c.width - d.width).abs() < EPS && (c.height - d.height).abs() < EPS);
        assert!(inside(c), "{c:?}");
        assert!((aspect_px(c, image) - AREA_ASPECT).abs() < EPS);
    }

    #[test]
    fn tiny_crop_is_limited_to_one_percent() {
        let image = px(7680, 2160);
        let c = clamp_crop(
            Crop {
                x: 0.5,
                y: 0.5,
                width: 0.001,
                height: 0.001,
            },
            image,
            AREA_ASPECT,
        );
        assert!(c.width >= 0.01 - EPS && c.height >= 0.01 - EPS, "{c:?}");
        assert!((aspect_px(c, image) - AREA_ASPECT).abs() < EPS);
        assert!(inside(c));
    }

    #[test]
    fn invalid_crop_becomes_default() {
        let image = px(7680, 2160);
        let d = default_crop(image, AREA_ASPECT);
        for bad in [
            Crop { x: f64::NAN, ..d },
            Crop {
                width: f64::INFINITY,
                ..d
            },
        ] {
            assert_eq!(clamp_crop(bad, image, AREA_ASPECT), d);
        }
    }

    #[test]
    fn degenerate_inputs_give_full_crop() {
        let full = Crop {
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
        };
        assert_eq!(default_crop(px(0, 0), AREA_ASPECT), full);
        for aspect in [0.0, f64::NAN, f64::INFINITY, -1.0] {
            assert_eq!(default_crop(px(1920, 1080), aspect), full);
            assert_eq!(clamp_crop(full, px(1920, 1080), aspect), full);
        }
    }

    #[test]
    fn crop_roundtrips_through_json() {
        let c = default_crop(px(7680, 2160), AREA_ASPECT);
        let json = serde_json::to_string(&c).unwrap();
        assert_eq!(serde_json::from_str::<Crop>(&json).unwrap(), c);
    }
}
