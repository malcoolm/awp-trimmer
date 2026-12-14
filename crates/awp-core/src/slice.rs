//! Řezání: z obrázku a výřezu řez pro každý displej přesně v jeho rozlišení (spec 7.4).

use std::collections::BTreeSet;
use std::io::{Cursor, Write};
use std::path::Path;

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{
    DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageFormat, ImageReader, Rgb,
    RgbImage,
};

use crate::crop::{Crop, SourceRect, clamp_crop, source_rect};
use crate::display::PixelSize;
use crate::layout::{PhysicalLayout, RectMm};
use crate::setup::{Setup, SetupMember};

/// Chyba načtení nebo uložení obrázku.
#[derive(Debug, thiserror::Error)]
pub enum SliceError {
    #[error("obrázek nejde přečíst: {0}")]
    Read(#[from] std::io::Error),
    #[error("nepodporovaný formát obrázku (podporované jsou JPEG, PNG a WebP)")]
    UnsupportedFormat,
    #[error("obrázek je poškozený: {0}")]
    Decode(String),
    #[error("řez nejde uložit: {0}")]
    Encode(String),
}

/// Chyba při dekódování: i předčasný konec dat je poškozený obrázek, ne chyba čtení.
fn decode_error(e: image::ImageError) -> SliceError {
    match e {
        image::ImageError::Unsupported(_) => SliceError::UnsupportedFormat,
        e => SliceError::Decode(e.to_string()),
    }
}

/// Načte obrázek JPEG, PNG nebo WebP podle obsahu (ne přípony), použije orientaci z EXIF
/// a vrátí RGB (průhlednost složená na černou). Originál se jen čte.
pub fn load_image(path: &Path) -> Result<RgbImage, SliceError> {
    let bytes = std::fs::read(path)?;
    let format = match image::guess_format(&bytes) {
        Ok(f @ (ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP)) => f,
        _ => return Err(SliceError::UnsupportedFormat),
    };
    let reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut decoder = reader.into_decoder().map_err(decode_error)?;
    let orientation = decoder.orientation().map_err(decode_error)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(decode_error)?;
    image.apply_orientation(orientation);
    let rgba = image.to_rgba8();
    Ok(RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let over_black = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
        Rgb([over_black(r), over_black(g), over_black(b)])
    }))
}

/// Řez jednoho displeje (člena sestavy; zrcadlená skupina má jeden řez).
#[derive(Debug, Clone)]
pub struct Slice {
    pub member: SetupMember,
    pub image: RgbImage,
}

/// Jádro Catmull-Rom (`a = -0.5`).
fn catmull_rom(t: f64) -> f64 {
    let t = t.abs();
    if t < 1.0 {
        1.5 * t * t * t - 2.5 * t * t + 1.0
    } else if t < 2.0 {
        -0.5 * t * t * t + 2.5 * t * t - 4.0 * t + 2.0
    } else {
        0.0
    }
}

/// Váhy jedné osy: pro každý cílový pixel dvojice (index zdroje, váha), součet vah 1.
/// Střed cílového pixelu `i` leží ve zdroji na `start + (i + 0.5) · len / dst`; při
/// zmenšování se jádro roztáhne o poměr zmenšení. Vzorkují se jen pixely se středem
/// uvnitř obdélníku (a obrázku), za okrajem se opakuje okrajový pixel: do řezu se tak
/// nedostane nic zpoza displeje, ani z mezery mezi displeji.
fn axis_weights(dst: u32, start: f64, len: f64, src_len: u32) -> Vec<Vec<(usize, f32)>> {
    let ratio = len / f64::from(dst);
    let scale = ratio.max(1.0);
    let support = 2.0 * scale;
    let last = i64::from(src_len) - 1;
    let lo = ((start - 0.5).ceil() as i64).clamp(0, last);
    let hi = ((start + len - 0.5).floor() as i64).clamp(lo, last);
    (0..dst)
        .map(|i| {
            let center = start + (f64::from(i) + 0.5) * ratio;
            let mut taps: Vec<(usize, f64)> = Vec::new();
            let from = (center - support).floor() as i64;
            let to = (center + support).ceil() as i64;
            for j in from..=to {
                let w = catmull_rom((j as f64 + 0.5 - center) / scale);
                if w == 0.0 {
                    continue;
                }
                let idx = j.clamp(lo, hi) as usize;
                match taps.iter_mut().find(|(k, _)| *k == idx) {
                    Some(tap) => tap.1 += w,
                    None => taps.push((idx, w)),
                }
            }
            let sum: f64 = taps.iter().map(|(_, w)| w).sum();
            if taps.is_empty() || sum.abs() < 1e-12 {
                let idx = (center.floor() as i64).clamp(lo, hi) as usize;
                return vec![(idx, 1.0)];
            }
            taps.into_iter()
                .map(|(k, w)| (k, (w / sum) as f32))
                .collect()
        })
        .collect()
}

/// Převzorkuje desetinný obdélník `src` (pixely obrázku) na `size`. Vzorkuje přímo
/// z desetinných souřadnic (bez zaokrouhlení na celé pixely), takže sousední řezy
/// navazují; nic mimo obdélník se nepoužije (přesah za obrázek vyplní jeho okraj).
pub fn resample(image: &RgbImage, src: SourceRect, size: PixelSize) -> RgbImage {
    let (w, h) = (size.width, size.height);
    if w == 0 || h == 0 || image.width() == 0 || image.height() == 0 {
        return RgbImage::new(w, h);
    }
    let valid = [src.x, src.y, src.width, src.height]
        .iter()
        .all(|v| v.is_finite());
    let src = if valid {
        src
    } else {
        SourceRect {
            x: 0.0,
            y: 0.0,
            width: f64::from(image.width()),
            height: f64::from(image.height()),
        }
    };
    let xs = axis_weights(w, src.x, src.width, image.width());
    let ys = axis_weights(h, src.y, src.height, image.height());
    // Vodorovně jen řádky, které svislý průchod potřebuje.
    let first_row = ys.iter().flatten().map(|(k, _)| *k).min().unwrap_or(0);
    let last_row = ys.iter().flatten().map(|(k, _)| *k).max().unwrap_or(0);
    let rows = last_row - first_row + 1;
    let wu = w as usize;
    let mut horizontal = vec![0.0f32; rows * wu * 3];
    for r in 0..rows {
        let y = (first_row + r) as u32;
        for (i, taps) in xs.iter().enumerate() {
            let mut acc = [0.0f32; 3];
            for &(k, wt) in taps {
                let px = image.get_pixel(k as u32, y).0;
                for c in 0..3 {
                    acc[c] += f32::from(px[c]) * wt;
                }
            }
            horizontal[(r * wu + i) * 3..(r * wu + i) * 3 + 3].copy_from_slice(&acc);
        }
    }
    let mut out = RgbImage::new(w, h);
    for (j, taps) in ys.iter().enumerate() {
        for i in 0..wu {
            let mut acc = [0.0f32; 3];
            for &(k, wt) in taps {
                let base = ((k - first_row) * wu + i) * 3;
                for c in 0..3 {
                    acc[c] += horizontal[base + c] * wt;
                }
            }
            let px = acc.map(|v| v.round().clamp(0.0, 255.0) as u8);
            out.put_pixel(i as u32, j as u32, Rgb(px));
        }
    }
    out
}

/// Řezy pro displeje `members` v rozložení: výřez `crop` (omezený pro `area`, takže stačí
/// i uložený výřez po změně oblasti) namapovaný na `area`, každý řez v `pixel_size` svého
/// displeje ze sestavy.
pub fn slice(
    image: &RgbImage,
    setup: &Setup,
    layout: &PhysicalLayout,
    members: &BTreeSet<SetupMember>,
    area: RectMm,
    crop: Crop,
) -> Vec<Slice> {
    let size = PixelSize {
        width: image.width(),
        height: image.height(),
    };
    let crop = clamp_crop(crop, size, area.width / area.height);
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
            let src = source_rect(area, crop, size, l.rect);
            Some(Slice {
                member: l.member.clone(),
                image: resample(image, src, target),
            })
        })
        .collect()
}

/// Uloží řez jako PNG (originál se nikdy nepřepisuje: volající dává novou cestu).
pub fn save_png(image: &RgbImage, path: &Path) -> Result<(), SliceError> {
    let encode = |e: &dyn std::fmt::Display| SliceError::Encode(e.to_string());
    let file = std::fs::File::create(path).map_err(|e| encode(&e))?;
    let mut writer = std::io::BufWriter::new(file);
    PngEncoder::new_with_quality(&mut writer, CompressionType::Fast, FilterType::Adaptive)
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            ExtendedColorType::Rgb8,
        )
        .map_err(|e| encode(&e))?;
    writer.flush().map_err(|e| encode(&e))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use image::codecs::jpeg::JpegEncoder;
    use image::codecs::png::PngEncoder;
    use image::codecs::webp::WebPEncoder;
    use image::{ExtendedColorType, ImageEncoder, Rgb, RgbImage, Rgba, RgbaImage};

    use super::*;

    fn pattern(width: u32, height: u32) -> RgbImage {
        RgbImage::from_fn(width, height, |x, y| {
            Rgb([(x * 60) as u8, (y * 80) as u8, ((x + y) * 30) as u8])
        })
    }

    fn png_bytes(img: &RgbImage, exif: Option<Vec<u8>>) -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = PngEncoder::new(&mut out);
        if let Some(exif) = exif {
            enc.set_exif_metadata(exif).unwrap();
        }
        enc.write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            ExtendedColorType::Rgb8,
        )
        .unwrap();
        out
    }

    fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn loads_png_jpeg_and_webp() {
        let dir = tempfile::tempdir().unwrap();
        let img = pattern(4, 3);
        let png = write(dir.path(), "a.png", &png_bytes(&img, None));
        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg, 100)
            .write_image(img.as_raw(), 4, 3, ExtendedColorType::Rgb8)
            .unwrap();
        let jpeg = write(dir.path(), "a.jpg", &jpeg);
        let mut webp = Vec::new();
        WebPEncoder::new_lossless(&mut webp)
            .write_image(img.as_raw(), 4, 3, ExtendedColorType::Rgb8)
            .unwrap();
        let webp = write(dir.path(), "a.webp", &webp);

        assert_eq!(load_image(&png).unwrap(), img);
        assert_eq!(load_image(&webp).unwrap(), img);
        assert_eq!(load_image(&jpeg).unwrap().dimensions(), (4, 3));
    }

    #[test]
    fn format_is_detected_from_content() {
        let dir = tempfile::tempdir().unwrap();
        let img = pattern(4, 3);
        let path = write(dir.path(), "obrazek.jpg", &png_bytes(&img, None));
        assert_eq!(load_image(&path).unwrap(), img);
    }

    #[test]
    fn unknown_content_is_unsupported() {
        let dir = tempfile::tempdir().unwrap();
        let text = write(dir.path(), "obrazek.png", b"tohle neni obrazek");
        assert!(matches!(
            load_image(&text),
            Err(SliceError::UnsupportedFormat)
        ));
        let gif = write(
            dir.path(),
            "obrazek.gif",
            b"GIF89a\x01\x00\x01\x00\x00\x00\x00;",
        );
        assert!(matches!(
            load_image(&gif),
            Err(SliceError::UnsupportedFormat)
        ));
    }

    #[test]
    fn truncated_png_is_decode_error() {
        let dir = tempfile::tempdir().unwrap();
        let bytes = png_bytes(&pattern(4, 3), None);
        let path = write(dir.path(), "a.png", &bytes[..bytes.len() / 2]);
        assert!(matches!(load_image(&path), Err(SliceError::Decode(_))));
    }

    #[test]
    fn missing_file_is_read_error() {
        let dir = tempfile::tempdir().unwrap();
        let result = load_image(&dir.path().join("neni.png"));
        assert!(matches!(result, Err(SliceError::Read(_))));
    }

    #[test]
    fn transparent_pixels_become_black() {
        let dir = tempfile::tempdir().unwrap();
        let mut img = RgbaImage::new(2, 1);
        img.put_pixel(0, 0, Rgba([200, 100, 50, 0]));
        img.put_pixel(1, 0, Rgba([200, 100, 50, 255]));
        let mut bytes = Vec::new();
        PngEncoder::new(&mut bytes)
            .write_image(img.as_raw(), 2, 1, ExtendedColorType::Rgba8)
            .unwrap();
        let path = write(dir.path(), "a.png", &bytes);
        let loaded = load_image(&path).unwrap();
        assert_eq!(loaded.get_pixel(0, 0), &Rgb([0, 0, 0]));
        assert_eq!(loaded.get_pixel(1, 0), &Rgb([200, 100, 50]));
    }

    /// Minimální EXIF (TIFF, big-endian) s jedinou značkou Orientation.
    fn exif_orientation(value: u16) -> Vec<u8> {
        let mut e = b"MM\x00\x2a\x00\x00\x00\x08".to_vec();
        e.extend_from_slice(&1u16.to_be_bytes());
        e.extend_from_slice(&0x0112u16.to_be_bytes());
        e.extend_from_slice(&3u16.to_be_bytes());
        e.extend_from_slice(&1u32.to_be_bytes());
        e.extend_from_slice(&value.to_be_bytes());
        e.extend_from_slice(&[0, 0]);
        e.extend_from_slice(&0u32.to_be_bytes());
        e
    }

    #[test]
    fn exif_orientation_is_applied() {
        let dir = tempfile::tempdir().unwrap();
        let img = pattern(4, 2);
        let path = write(
            dir.path(),
            "a.png",
            &png_bytes(&img, Some(exif_orientation(6))),
        );
        let loaded = load_image(&path).unwrap();
        assert_eq!(loaded.dimensions(), (2, 4));
        assert_eq!(loaded.get_pixel(0, 0), img.get_pixel(0, 1));
    }

    mod slicing {
        use std::collections::{BTreeMap, BTreeSet};

        use image::{Rgb, RgbImage};

        use super::*;
        use crate::crop::{Crop, SourceRect, continuous_area, default_crop, source_rect};
        use crate::display::{Display, PixelSize, Rotation, SizeMm};
        use crate::fixtures::*;
        use crate::layout::{PhysicalLayout, RectMm, derive_layout};
        use crate::setup::{Setup, SetupMember};

        struct Prepared {
            setup: Setup,
            layout: PhysicalLayout,
            all: BTreeSet<SetupMember>,
            area: RectMm,
        }

        fn prepare(displays: &[Display], gap: f64) -> Prepared {
            let setup = Setup::from_displays(displays);
            let layout = derive_layout(&setup, gap, &BTreeMap::new());
            let all: BTreeSet<_> = setup.displays.iter().map(|d| d.member.clone()).collect();
            let area = continuous_area(&layout, &all).unwrap();
            Prepared {
                setup,
                layout,
                all,
                area,
            }
        }

        fn crop_for(p: &Prepared, image: &RgbImage) -> Crop {
            let size = PixelSize {
                width: image.width(),
                height: image.height(),
            };
            default_crop(size, p.area.width / p.area.height)
        }

        fn run(p: &Prepared, image: &RgbImage) -> Vec<Slice> {
            slice(
                image,
                &p.setup,
                &p.layout,
                &p.all,
                p.area,
                crop_for(p, image),
            )
        }

        fn rect_of(p: &Prepared, m: &SetupMember) -> RectMm {
            p.layout
                .displays
                .iter()
                .find(|d| &d.member == m)
                .unwrap()
                .rect
        }

        fn slice_of<'a>(slices: &'a [Slice], m: &SetupMember) -> &'a RgbImage {
            &slices.iter().find(|s| &s.member == m).unwrap().image
        }

        fn sizes(slices: &[Slice], setup: &Setup) -> Vec<(u32, u32)> {
            setup
                .displays
                .iter()
                .map(|d| slice_of(slices, &d.member).dimensions())
                .collect()
        }

        #[test]
        fn identity_resample_keeps_pixels() {
            let img = RgbImage::from_fn(16, 9, |x, y| {
                let h = (x * 7919 + y * 104_729) % 251;
                Rgb([h as u8, (h * 3 % 256) as u8, (255 - h) as u8])
            });
            let src = SourceRect {
                x: 0.0,
                y: 0.0,
                width: 16.0,
                height: 9.0,
            };
            let out = resample(
                &img,
                src,
                PixelSize {
                    width: 16,
                    height: 9,
                },
            );
            assert_eq!(out, img);
        }

        #[test]
        fn uniform_image_stays_uniform() {
            let img = RgbImage::from_pixel(64, 36, Rgb([90, 140, 200]));
            let src = SourceRect {
                x: 3.3,
                y: 2.1,
                width: 50.2,
                height: 28.7,
            };
            let out = resample(
                &img,
                src,
                PixelSize {
                    width: 17,
                    height: 11,
                },
            );
            assert_eq!(out.dimensions(), (17, 11));
            assert!(out.pixels().all(|p| *p == Rgb([90, 140, 200])));
        }

        #[test]
        fn slices_have_display_pixel_size() {
            let img = RgbImage::from_pixel(960, 270, Rgb([10, 20, 30]));

            let p = prepare(&verified_displays(), 0.0);
            let slices = run(&p, &img);
            assert_eq!(slices.len(), 3);
            assert_eq!(
                sizes(&slices, &p.setup),
                [(3024, 1964), (1920, 1080), (1920, 1080)]
            );

            let mut scaled = verified_displays();
            scaled[0].frame.width = 1800.0;
            scaled[0].frame.height = 1169.0;
            scaled[0].pixel_size = PixelSize {
                width: 3600,
                height: 2338,
            };
            let p = prepare(&scaled, 0.0);
            let n = member(&p.setup, &BUILTIN);
            assert_eq!(slice_of(&run(&p, &img), &n).dimensions(), (3600, 2338));

            let mut rotated = verified_displays();
            rotated[2].frame.y = -1920.0;
            rotated[2].frame.width = 1080.0;
            rotated[2].frame.height = 1920.0;
            rotated[2].pixel_size = PixelSize {
                width: 1080,
                height: 1920,
            };
            rotated[2].physical_mm = Some(SizeMm {
                width: DELL_MM.1,
                height: DELL_MM.0,
            });
            rotated[2].rotation = Rotation::R90;
            let p = prepare(&rotated, 0.0);
            let r = member(&p.setup, &DELL_R);
            assert_eq!(slice_of(&run(&p, &img), &r).dimensions(), (1080, 1920));
        }

        #[test]
        fn mirrored_group_has_one_slice() {
            let mut displays = verified_displays();
            displays[2].frame = displays[1].frame;
            displays[2].mirror_of = Some(2);
            let p = prepare(&displays, 0.0);
            let img = RgbImage::from_pixel(96, 54, Rgb([1, 2, 3]));
            assert_eq!(run(&p, &img).len(), 2);
        }

        fn two_dells(gap: f64) -> Prepared {
            prepare(
                &[dell(2, DELL_L, 0.0, 0.0), dell(3, DELL_R, 1920.0, 0.0)],
                gap,
            )
        }

        #[test]
        fn gap_is_left_out() {
            let p = two_dells(50.0);
            let (w, h) = (3000u32, 815u32);
            let size = PixelSize {
                width: w,
                height: h,
            };
            let crop = default_crop(size, p.area.width / p.area.height);
            let l = source_rect(p.area, crop, size, rect_of(&p, &member(&p.setup, &DELL_L)));
            let r = source_rect(p.area, crop, size, rect_of(&p, &member(&p.setup, &DELL_R)));
            let (gap_from, gap_to) = (l.x + l.width, r.x);
            assert!(
                gap_to - gap_from > 50.0,
                "mezera ve zdroji {gap_from}..{gap_to}"
            );
            let img = RgbImage::from_fn(w, h, |x, _| {
                let c = f64::from(x) + 0.5;
                if c >= gap_from && c <= gap_to {
                    Rgb([255, 0, 0])
                } else {
                    Rgb([0, 0, 255])
                }
            });
            for s in slice(&img, &p.setup, &p.layout, &p.all, p.area, crop) {
                assert!(
                    s.image.pixels().all(|px| px.0[0] <= px.0[2]),
                    "červená v řezu"
                );
            }
        }

        /// Poloha (mm) nejtmavšího sloupce v řádku `row` řezu displeje s obdélníkem `rect`.
        fn dark_column_mm(img: &RgbImage, row: u32, rect: RectMm) -> f64 {
            let col = (0..img.width())
                .min_by_key(|&x| img.get_pixel(x, row).0[0])
                .unwrap();
            rect.x + (f64::from(col) + 0.5) * rect.width / f64::from(img.width())
        }

        #[test]
        fn edges_meet_across_densities() {
            let p = prepare(&verified_displays(), 0.0);
            let (w, h) = (2048u32, 960u32);
            let size = PixelSize {
                width: w,
                height: h,
            };
            let crop = default_crop(size, p.area.width / p.area.height);
            let scale = crop.width * f64::from(w) / p.area.width;
            let target_mm = 450.0;
            let col = (crop.x * f64::from(w) + (target_mm - p.area.x) * scale).floor();
            let line_mm = p.area.x + ((col + 0.5) - crop.x * f64::from(w)) / scale;
            let img = RgbImage::from_fn(w, h, |x, _| {
                if f64::from(x) == col {
                    Rgb([0, 0, 0])
                } else {
                    Rgb([255, 255, 255])
                }
            });
            let slices = slice(&img, &p.setup, &p.layout, &p.all, p.area, crop);
            let n = member(&p.setup, &BUILTIN);
            let l = member(&p.setup, &DELL_L);
            let in_notebook = dark_column_mm(slice_of(&slices, &n), 0, rect_of(&p, &n));
            let dell = slice_of(&slices, &l);
            let in_dell = dark_column_mm(dell, dell.height() - 1, rect_of(&p, &l));
            assert!(
                (in_notebook - in_dell).abs() <= 0.3,
                "{in_notebook} vs {in_dell}"
            );
            assert!(
                (in_notebook - line_mm).abs() <= 0.3,
                "{in_notebook} vs {line_mm}"
            );
        }

        #[test]
        fn stale_crop_is_clamped() {
            let img = RgbImage::from_pixel(1200, 170, Rgb([5, 5, 5]));
            let size = PixelSize {
                width: 1200,
                height: 170,
            };
            let without_gap = two_dells(0.0);
            let crop = default_crop(size, without_gap.area.width / without_gap.area.height);
            let p = two_dells(100.0);
            let slices = slice(&img, &p.setup, &p.layout, &p.all, p.area, crop);
            assert_eq!(sizes(&slices, &p.setup), [(1920, 1080), (1920, 1080)]);
            assert!(
                slices
                    .iter()
                    .all(|s| s.image.pixels().all(|px| *px == Rgb([5, 5, 5])))
            );
        }

        #[test]
        fn original_is_unchanged() {
            let dir = tempfile::tempdir().unwrap();
            let original = dir.path().join("original.png");
            save_png(
                &RgbImage::from_fn(192, 54, |x, y| Rgb([x as u8, y as u8, 7])),
                &original,
            )
            .unwrap();
            let before = std::fs::read(&original).unwrap();
            let img = load_image(&original).unwrap();
            let p = two_dells(0.0);
            for (i, s) in run(&p, &img).iter().enumerate() {
                save_png(&s.image, &dir.path().join(format!("rez-{i}.png"))).unwrap();
            }
            assert_eq!(std::fs::read(&original).unwrap(), before);
        }

        #[test]
        fn save_png_roundtrips() {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("rez.png");
            let img = RgbImage::from_fn(5, 4, |x, y| Rgb([(x * 50) as u8, (y * 60) as u8, 9]));
            save_png(&img, &path).unwrap();
            assert_eq!(load_image(&path).unwrap(), img);
        }
    }
}
