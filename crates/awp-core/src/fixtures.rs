//! Testovací pomocníci: displeje a sestava ze skutečného ověření (`docs/macos-overeni.md`).

use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder, Rgb, RgbImage};

use crate::display::{Display, DisplayIdentity, PixelSize, PointRect, Rotation, SizeMm};
use crate::setup::{Setup, SetupMember};

pub const BUILTIN: DisplayIdentity = DisplayIdentity {
    vendor: 1552,
    model: 41052,
    serial: 4_251_086_178,
};
pub const DELL_L: DisplayIdentity = DisplayIdentity {
    vendor: 4268,
    model: 41180,
    serial: 809_846_082,
};
pub const DELL_R: DisplayIdentity = DisplayIdentity {
    vendor: 4268,
    model: 53466,
    serial: 808_465_996,
};

pub const NOTEBOOK_MM: (f64, f64) = (301.214, 195.630);
pub const DELL_MM: (f64, f64) = (530.087, 301.451);

/// Displej s rámcem v bodech, pixely a fyzickou velikostí.
pub fn display(
    system_id: u32,
    identity: DisplayIdentity,
    frame: (f64, f64, f64, f64),
    px: (u32, u32),
    mm: (f64, f64),
) -> Display {
    Display {
        system_id,
        identity,
        name: format!("Displej {system_id}"),
        builtin: false,
        pixel_size: PixelSize {
            width: px.0,
            height: px.1,
        },
        native_pixels: None,
        frame: PointRect {
            x: frame.0,
            y: frame.1,
            width: frame.2,
            height: frame.3,
        },
        rotation: Rotation::R0,
        physical_mm: Some(SizeMm {
            width: mm.0,
            height: mm.1,
        }),
        mirror_of: None,
    }
}

pub fn notebook(frame: (f64, f64, f64, f64)) -> Display {
    let mut d = display(1, BUILTIN, frame, (3024, 1964), NOTEBOOK_MM);
    d.builtin = true;
    d
}

pub fn dell(system_id: u32, identity: DisplayIdentity, x: f64, y: f64) -> Display {
    display(
        system_id,
        identity,
        (x, y, 1920.0, 1080.0),
        (1920, 1080),
        DELL_MM,
    )
}

/// Sestava z ověření: notebook v počátku, oba Delly nad ním.
pub fn verified_displays() -> Vec<Display> {
    vec![
        notebook((0.0, 0.0, 1512.0, 982.0)),
        dell(2, DELL_L, -1080.0, -1080.0),
        dell(3, DELL_R, 840.0, -1080.0),
    ]
}

pub fn verified_setup() -> Setup {
    Setup::from_displays(&verified_displays())
}

/// Člen sestavy s danou identitou.
pub fn member(setup: &Setup, identity: &DisplayIdentity) -> SetupMember {
    setup
        .displays
        .iter()
        .find(|d| d.member.identities.iter().any(|m| &m.identity == identity))
        .map(|d| d.member.clone())
        .expect("člen se zadanou identitou")
}

/// Syntetický obrázek se vzorem, ve kterém se liší každý pixel.
pub fn pattern(width: u32, height: u32) -> RgbImage {
    RgbImage::from_fn(width, height, |x, y| {
        Rgb([(x * 60) as u8, (y * 80) as u8, ((x + y) * 30) as u8])
    })
}

/// PNG z obrázku, volitelně s EXIF metadaty.
pub fn png_bytes(img: &RgbImage, exif: Option<Vec<u8>>) -> Vec<u8> {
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

/// Minimální EXIF (TIFF, big-endian) s jedinou značkou Orientation.
pub fn exif_orientation(value: u16) -> Vec<u8> {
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
