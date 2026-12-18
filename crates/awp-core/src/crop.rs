//! Výřez: která část obrázku padne na oblast displejů (spec 7.4).
//!
//! Výřez je obdélník v poměrných souřadnicích obrázku (0–1), takže nezávisí na rozlišení
//! náhledu ani displejů. Mapuje se na oblast v mm (obrys souvislých displejů, nebo jeden
//! displej s vlastním pozadím). Poměr stran výřezu v pixelech obrázku je vždy roven poměru
//! stran oblasti, obraz se tedy nedeformuje, a výřez nikdy nepřesahuje obrázek, takže na
//! displejích nezůstane prázdné místo.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::display::PixelSize;
use crate::layout::{PhysicalLayout, RectMm};
use crate::setup::{Setup, SetupMember};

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

/// Nejbližší platný výřez: poměr stran `target_aspect` (zachová šířku, výšku dopočítá
/// a zadanou výšku nepoužije), nejvýš co největší, nejméně 1 % obrázku (pokud se to
/// s maximem nevylučuje), celý uvnitř obrázku, střed co nejblíž požadovanému.
/// Neplatný výřez (NaN, nekonečno, nekladná šířka) → `default_crop`; neplatný obrázek
/// nebo poměr → celý obrázek.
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
    let (max_w, _) = largest(r);
    // Šířka nejdřív do mezí, teprve pak výška: obří nebo nepatrná šířka by jinak přetekla.
    let min_w = MIN_CROP.max(MIN_CROP * r).min(max_w);
    let width = crop.width.clamp(min_w, max_w);
    let height = width / r;
    let center_x = crop.x + crop.width / 2.0;
    let center_y = crop.y + crop.width / r / 2.0;
    Crop {
        x: (center_x - width / 2.0).clamp(0.0, (1.0 - width).max(0.0)),
        y: (center_y - height / 2.0).clamp(0.0, (1.0 - height).max(0.0)),
        width,
        height,
    }
}

/// Obdélník v pixelech obrázku (desetinný, pro převzorkování).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SourceRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Obrys souvislých displejů v rozložení; `None`, když žádný displej není souvislý.
pub fn continuous_area(
    layout: &PhysicalLayout,
    continuous: &BTreeSet<SetupMember>,
) -> Option<RectMm> {
    let rects: Vec<RectMm> = layout
        .displays
        .iter()
        .filter(|d| continuous.contains(&d.member))
        .map(|d| d.rect)
        .collect();
    if rects.is_empty() {
        return None;
    }
    let left = rects.iter().map(|r| r.x).fold(f64::MAX, f64::min);
    let top = rects.iter().map(|r| r.y).fold(f64::MAX, f64::min);
    let right = rects.iter().map(|r| r.x + r.width).fold(f64::MIN, f64::max);
    let bottom = rects
        .iter()
        .map(|r| r.y + r.height)
        .fold(f64::MIN, f64::max);
    Some(RectMm {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    })
}

/// Obdélník displeje `display` (mm) v pixelech obrázku pro výřez `crop` namapovaný na
/// `area`. Měřítko je na obou osách stejné, takže sousední displeje na sebe v obrázku
/// přesně navazují.
///
/// Výřez musí pocházet z `default_crop` nebo `clamp_crop` s poměrem
/// `area.width / area.height` této oblasti; uložený výřez se po změně oblasti (mezera,
/// režim displeje) nejdřív znovu omezí, jinak by obdélník mohl přesahovat obrázek.
/// Kvůli zaokrouhlení v plovoucí čárce může okraj přesáhnout obrázek o zlomek pixelu;
/// řezání ho proto ořízne na hranice obrázku.
pub fn source_rect(area: RectMm, crop: Crop, image: PixelSize, display: RectMm) -> SourceRect {
    let (img_w, img_h) = (f64::from(image.width), f64::from(image.height));
    let scale = if area.width > 0.0 {
        crop.width * img_w / area.width
    } else {
        0.0
    };
    SourceRect {
        x: crop.x * img_w + (display.x - area.x) * scale,
        y: crop.y * img_h + (display.y - area.y) * scale,
        width: display.width * scale,
        height: display.height * scale,
    }
}

/// Celý obrázek `image` v mm pod displeji rozmístění `layout`, jak ho nakrájí krájení
/// (výchozí výřez přes obrys všech displejů); `None` bez displejů.
pub fn preview_rect(layout: &PhysicalLayout, image: PixelSize) -> Option<RectMm> {
    let members = layout.displays.iter().map(|d| d.member.clone()).collect();
    let area = continuous_area(layout, &members)?;
    Some(image_rect_mm(
        area,
        default_crop(image, area.width / area.height),
    ))
}

/// Celý obrázek v mm, když se výřez `crop` namapuje na oblast `area` (pro náhled v okně:
/// část obrázku mimo výřez přesahuje oblast).
pub fn image_rect_mm(area: RectMm, crop: Crop) -> RectMm {
    let width = area.width / crop.width;
    let height = area.height / crop.height;
    RectMm {
        x: area.x - crop.x * width,
        y: area.y - crop.y * height,
        width,
        height,
    }
}

/// Displej, na kterém by se obrázek zvětšoval: kolikrát je pixel zdroje větší než pixel
/// displeje.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LowResolution {
    pub member: SetupMember,
    pub magnification: f64,
}

/// Zvětšení do 1 % se nehlásí (zaokrouhlení u obrázku přesně v rozlišení displeje).
const LOW_RESOLUTION_TOLERANCE: f64 = 1.01;

/// Upozornění na rozlišení pro displeje `members` (v rozložení), výřez namapovaný na
/// `area`. Cílem je `pixel_size` displeje ze sestavy (do něj se řeže).
pub fn low_resolution(
    setup: &Setup,
    layout: &PhysicalLayout,
    members: &BTreeSet<SetupMember>,
    area: RectMm,
    crop: Crop,
    image: PixelSize,
) -> Vec<LowResolution> {
    layout
        .displays
        .iter()
        .filter(|l| members.contains(&l.member))
        .filter_map(|l| {
            let target = setup
                .displays
                .iter()
                .find(|d| d.member == l.member)?
                .display
                .pixel_size;
            let src = source_rect(area, crop, image, l.rect);
            // Displej bez plochy ve zdroji (nulový obdélník) se nehlásí: zvětšení by bylo
            // nekonečné a nešlo by uložit do JSON.
            if !(src.width > 0.0 && src.height > 0.0) {
                return None;
            }
            let magnification =
                (f64::from(target.width) / src.width).max(f64::from(target.height) / src.height);
            (magnification > LOW_RESOLUTION_TOLERANCE).then(|| LowResolution {
                member: l.member.clone(),
                magnification,
            })
        })
        .collect()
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

    fn two_side_by_side() -> PhysicalLayout {
        use crate::layout::LayoutDisplay;
        use crate::setup::SetupMember;
        let display = |ordinal: u32, x: f64| LayoutDisplay {
            member: SetupMember {
                identities: Vec::new(),
                ordinal,
            },
            rect: RectMm {
                x,
                y: 0.0,
                width: 100.0,
                height: 50.0,
            },
        };
        PhysicalLayout {
            displays: vec![display(0, 0.0), display(1, 100.0)],
        }
    }

    #[test]
    fn preview_rect_matching_aspect_is_outline() {
        let rect = preview_rect(&two_side_by_side(), px(400, 100)).unwrap();
        assert_eq!(
            rect,
            RectMm {
                x: 0.0,
                y: 0.0,
                width: 200.0,
                height: 50.0,
            }
        );
    }

    #[test]
    fn preview_rect_taller_image_extends_vertically() {
        let rect = preview_rect(&two_side_by_side(), px(400, 200)).unwrap();
        assert!(
            (rect.x).abs() < EPS && (rect.width - 200.0).abs() < EPS,
            "{rect:?}"
        );
        assert!(
            (rect.y + 25.0).abs() < EPS && (rect.height - 100.0).abs() < EPS,
            "{rect:?}"
        );
    }

    #[test]
    fn preview_rect_of_empty_layout_is_none() {
        assert_eq!(
            preview_rect(
                &PhysicalLayout {
                    displays: Vec::new()
                },
                px(400, 200)
            ),
            None
        );
    }

    #[test]
    fn image_rect_for_full_crop_is_area() {
        let area = RectMm {
            x: 10.0,
            y: 20.0,
            width: 200.0,
            height: 100.0,
        };
        assert_eq!(image_rect_mm(area, FULL), area);
    }

    #[test]
    fn image_rect_extends_beyond_area() {
        let area = RectMm {
            x: 0.0,
            y: 0.0,
            width: 200.0,
            height: 100.0,
        };
        let crop = Crop {
            x: 0.25,
            y: 0.0,
            width: 0.5,
            height: 1.0,
        };
        assert_eq!(
            image_rect_mm(area, crop),
            RectMm {
                x: -100.0,
                y: 0.0,
                width: 400.0,
                height: 100.0,
            }
        );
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
    fn extreme_finite_widths_do_not_panic() {
        let image = px(7680, 2160);
        for (width, aspect) in [(1.7e308, AREA_ASPECT), (1e308, 0.5), (5e-324, AREA_ASPECT)] {
            let c = clamp_crop(
                Crop {
                    x: 0.0,
                    y: 0.0,
                    width,
                    height: 1.0,
                },
                image,
                aspect,
            );
            assert!(
                inside(c) && c.width > 0.0 && c.height > 0.0,
                "{width}: {c:?}"
            );
            assert!(
                (aspect_px(c, image) - aspect).abs() < 1e-6,
                "{width}: {c:?}"
            );
        }
    }

    #[test]
    fn non_positive_width_becomes_default() {
        let image = px(7680, 2160);
        let d = default_crop(image, AREA_ASPECT);
        for width in [0.0, -0.3] {
            assert_eq!(clamp_crop(Crop { width, ..d }, image, AREA_ASPECT), d);
        }
    }

    #[test]
    fn inconsistent_height_does_not_move_centre() {
        let image = px(2160, 3840);
        let d = default_crop(image, AREA_ASPECT);
        let c = clamp_crop(Crop { height: -5.0, ..d }, image, AREA_ASPECT);
        assert_crop(c, d.x, d.y, d.width, d.height);
    }

    #[test]
    fn tall_image_crop_is_pushed_back_inside_vertically() {
        let image = px(2160, 3840);
        let d = default_crop(image, AREA_ASPECT);
        let top = clamp_crop(Crop { y: -0.2, ..d }, image, AREA_ASPECT);
        assert_crop(top, 0.0, 0.0, d.width, d.height);
        let bottom = clamp_crop(Crop { y: 0.95, ..d }, image, AREA_ASPECT);
        assert!((bottom.y + bottom.height - 1.0).abs() < EPS, "{bottom:?}");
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

    mod area {
        use std::collections::{BTreeMap, BTreeSet};

        use super::*;
        use crate::fixtures::*;
        use crate::layout::{PhysicalLayout, RectMm, derive_layout};
        use crate::setup::{Setup, SetupMember};

        fn verified() -> (Setup, PhysicalLayout, BTreeSet<SetupMember>) {
            let setup = verified_setup();
            let layout = derive_layout(&setup, 0.0, &BTreeMap::new(), &BTreeMap::new());
            let all = setup.displays.iter().map(|d| d.member.clone()).collect();
            (setup, layout, all)
        }

        fn rect_close(r: RectMm, x: f64, y: f64, w: f64, h: f64) -> bool {
            let c = |a: f64, b: f64| (a - b).abs() < 1e-3;
            c(r.x, x) && c(r.y, y) && c(r.width, w) && c(r.height, h)
        }

        fn rect_of(
            layout: &PhysicalLayout,
            setup: &Setup,
            id: &crate::display::DisplayIdentity,
        ) -> RectMm {
            let m = member(setup, id);
            layout.displays.iter().find(|d| d.member == m).unwrap().rect
        }

        #[test]
        fn continuous_area_of_verified_setup() {
            let (_, layout, all) = verified();
            let area = continuous_area(&layout, &all).unwrap();
            assert!(rect_close(area, 0.0, 0.0, 1062.986, 494.595), "{area:?}");
        }

        #[test]
        fn area_of_part_of_displays() {
            let (setup, layout, _) = verified();
            let dells: BTreeSet<_> = [member(&setup, &DELL_L), member(&setup, &DELL_R)].into();
            let area = continuous_area(&layout, &dells).unwrap();
            assert!(rect_close(area, 0.0, 0.0, 1062.986, 298.965), "{area:?}");
        }

        #[test]
        fn no_continuous_display_has_no_area() {
            let (_, layout, _) = verified();
            assert_eq!(continuous_area(&layout, &BTreeSet::new()), None);
        }

        #[test]
        fn source_rect_of_whole_area_is_whole_crop() {
            let area = RectMm {
                x: 10.0,
                y: 20.0,
                width: 600.0,
                height: 500.0,
            };
            let crop = Crop {
                x: 0.2,
                y: 0.0,
                width: 0.6,
                height: 1.0,
            };
            let r = source_rect(area, crop, px(1000, 500), area);
            let c = |a: f64, b: f64| (a - b).abs() < 1e-9;
            assert!(
                c(r.x, 200.0) && c(r.y, 0.0) && c(r.width, 600.0) && c(r.height, 500.0),
                "{r:?}"
            );
        }

        #[test]
        fn source_rects_of_neighbours_meet() {
            let (setup, layout, all) = verified();
            let area = continuous_area(&layout, &all).unwrap();
            let image = px(15360, 4320);
            let crop = default_crop(image, area.width / area.height);
            let l = source_rect(area, crop, image, rect_of(&layout, &setup, &DELL_L));
            let r = source_rect(area, crop, image, rect_of(&layout, &setup, &DELL_R));
            assert!((l.x + l.width - r.x).abs() < 1e-6, "{l:?} {r:?}");
        }

        fn warnings(image: PixelSize) -> Vec<LowResolution> {
            let (setup, layout, all) = verified();
            let area = continuous_area(&layout, &all).unwrap();
            let crop = default_crop(image, area.width / area.height);
            low_resolution(&setup, &layout, &all, area, crop, image)
        }

        fn magnification(
            w: &[LowResolution],
            setup: &Setup,
            id: &crate::display::DisplayIdentity,
        ) -> Option<f64> {
            let m = member(setup, id);
            w.iter().find(|x| x.member == m).map(|x| x.magnification)
        }

        #[test]
        fn small_image_warns_on_every_display() {
            let setup = verified_setup();
            let w = warnings(px(1920, 1080));
            assert_eq!(w.len(), 3);
            assert!((magnification(&w, &setup, &DELL_L).unwrap() - 2.0).abs() < 1e-4);
            assert!((magnification(&w, &setup, &BUILTIN).unwrap() - 5.558_183).abs() < 1e-4);
        }

        #[test]
        fn large_image_warns_only_where_needed() {
            let setup = verified_setup();
            let w = warnings(px(15360, 4320));
            assert_eq!(w.len(), 1);
            assert!((magnification(&w, &setup, &BUILTIN).unwrap() - 1.149_400).abs() < 1e-4);
        }

        #[test]
        fn low_resolution_pairs_displays_by_member() {
            let (setup, mut layout, all) = verified();
            let area = continuous_area(&layout, &all).unwrap();
            let image = px(15360, 4320);
            let crop = default_crop(image, area.width / area.height);
            layout.displays.reverse();
            let w = low_resolution(&setup, &layout, &all, area, crop, image);
            assert_eq!(w.len(), 1, "{w:?}");
            assert!((magnification(&w, &setup, &BUILTIN).unwrap() - 1.149_400).abs() < 1e-4);
        }

        #[test]
        fn zero_size_display_gives_no_infinite_warning() {
            let (setup, mut layout, all) = verified();
            let area = continuous_area(&layout, &all).unwrap();
            let image = px(15360, 4320);
            let crop = default_crop(image, area.width / area.height);
            layout.displays[0].rect.width = 0.0;
            let w = low_resolution(&setup, &layout, &all, area, crop, image);
            assert!(w.iter().all(|x| x.magnification.is_finite()), "{w:?}");
        }

        #[test]
        fn exact_resolution_is_not_low() {
            let setup = Setup::from_displays(&[dell(2, DELL_L, 0.0, 0.0)]);
            let layout = derive_layout(&setup, 0.0, &BTreeMap::new(), &BTreeMap::new());
            let members: BTreeSet<_> = [member(&setup, &DELL_L)].into();
            let area = layout.displays[0].rect;
            let image = px(1920, 1080);
            let crop = default_crop(image, area.width / area.height);
            assert!(low_resolution(&setup, &layout, &members, area, crop, image).is_empty());
        }

        #[test]
        fn slightly_small_image_is_reported() {
            let setup = Setup::from_displays(&[dell(2, DELL_L, 0.0, 0.0)]);
            let layout = derive_layout(&setup, 0.0, &BTreeMap::new(), &BTreeMap::new());
            let members: BTreeSet<_> = [member(&setup, &DELL_L)].into();
            let area = layout.displays[0].rect;
            let image = px(1880, 1058);
            let crop = default_crop(image, area.width / area.height);
            let w = low_resolution(&setup, &layout, &members, area, crop, image);
            assert_eq!(w.len(), 1, "{w:?}");
            assert!((w[0].magnification - 1.021).abs() < 1e-3, "{w:?}");
        }
    }

    #[test]
    fn crop_roundtrips_through_json() {
        let c = default_crop(px(7680, 2160), AREA_ASPECT);
        let json = serde_json::to_string(&c).unwrap();
        assert_eq!(serde_json::from_str::<Crop>(&json).unwrap(), c);
    }
}
