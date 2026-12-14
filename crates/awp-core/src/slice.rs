//! Řezání: z obrázku a výřezu řez pro každý displej přesně v jeho rozlišení (spec 7.4).

use std::io::Cursor;
use std::path::Path;

use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Rgb, RgbImage};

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
}
