//! Model displeje, jak ho hlásí systém, převedený do zobrazené orientace.

use serde::{Deserialize, Serialize};

/// Identita monitoru, podle které se pozná po odpojení a připojení.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DisplayIdentity {
    pub vendor: u32,
    pub model: u32,
    pub serial: u32,
}

/// Otočení displeje nastavené v systému.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Rotation {
    R0,
    R90,
    R180,
    R270,
}

impl Rotation {
    /// Otočení ve stupních (0, 90, 180 nebo 270).
    pub fn degrees(self) -> u16 {
        match self {
            Rotation::R0 => 0,
            Rotation::R90 => 90,
            Rotation::R180 => 180,
            Rotation::R270 => 270,
        }
    }

    /// Převede úhel ve stupních (s tolerancí ±0,5°) na otočení; jiné úhly nejsou platné.
    pub fn from_degrees(deg: f64) -> Option<Rotation> {
        let normalized = deg.rem_euclid(360.0);
        [
            (0.0, Rotation::R0),
            (90.0, Rotation::R90),
            (180.0, Rotation::R180),
            (270.0, Rotation::R270),
            (360.0, Rotation::R0),
        ]
        .into_iter()
        .find(|(angle, _)| (normalized - angle).abs() <= 0.5)
        .map(|(_, rotation)| rotation)
    }
}

/// Rozměr v pixelech.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PixelSize {
    pub width: u32,
    pub height: u32,
}

/// Pro texty pro uživatele: „3024 × 1964“.
impl std::fmt::Display for PixelSize {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} × {}", self.width, self.height)
    }
}

/// Fyzický rozměr v milimetrech.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SizeMm {
    pub width: f64,
    pub height: f64,
}

/// Obdélník v globálních souřadnicích macOS v bodech: počátek vlevo nahoře hlavního displeje,
/// y roste dolů.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PointRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Displej v aktuální sestavě. Rozměry jsou vždy v zobrazené orientaci.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Display {
    /// Systémové číslo displeje (CGDirectDisplayID); platí jen v aktuálním sezení.
    pub system_id: u32,
    pub identity: DisplayIdentity,
    pub name: String,
    pub builtin: bool,
    /// Rozlišení aktuálního režimu v pixelech (do něj se řeže, spec 7.4).
    pub pixel_size: PixelSize,
    /// Nativní rozlišení panelu v pixelech v zobrazené orientaci; `None`, když ho systém
    /// neprozradí. Slouží k odhadu fyzické velikosti nezávisle na zvoleném režimu.
    #[serde(default)]
    pub native_pixels: Option<PixelSize>,
    pub frame: PointRect,
    pub rotation: Rotation,
    /// `None`, když monitor fyzickou velikost nehlásí.
    pub physical_mm: Option<SizeMm>,
    /// Systémové číslo displeje, který tento zrcadlí.
    pub mirror_of: Option<u32>,
}

fn is_portrait(width: f64, height: f64) -> bool {
    height > width
}

/// Otočí rozměr do orientace `frame` (na šířku / na výšku); čtverec nemění.
pub fn orient_pixels(raw: PixelSize, frame: &PointRect) -> PixelSize {
    if raw.width == raw.height
        || is_portrait(f64::from(raw.width), f64::from(raw.height))
            == is_portrait(frame.width, frame.height)
    {
        raw
    } else {
        PixelSize {
            width: raw.height,
            height: raw.width,
        }
    }
}

/// Fyzický rozměr v orientaci `frame`; `None`, když je kterýkoli rozměr nulový nebo záporný.
pub fn physical_size(raw_mm: SizeMm, frame: &PointRect) -> Option<SizeMm> {
    if raw_mm.width <= 0.0 || raw_mm.height <= 0.0 {
        return None;
    }
    if raw_mm.width == raw_mm.height
        || is_portrait(raw_mm.width, raw_mm.height) == is_portrait(frame.width, frame.height)
    {
        Some(raw_mm)
    } else {
        Some(SizeMm {
            width: raw_mm.height,
            height: raw_mm.width,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(w: f64, h: f64) -> PointRect {
        PointRect {
            x: 0.0,
            y: 0.0,
            width: w,
            height: h,
        }
    }

    #[test]
    fn orient_keeps_landscape_for_landscape_frame() {
        assert_eq!(
            orient_pixels(
                PixelSize {
                    width: 1920,
                    height: 1080
                },
                &rect(1920.0, 1080.0)
            ),
            PixelSize {
                width: 1920,
                height: 1080
            }
        );
    }
    #[test]
    fn orient_swaps_for_portrait_frame() {
        assert_eq!(
            orient_pixels(
                PixelSize {
                    width: 1920,
                    height: 1080
                },
                &rect(1080.0, 1920.0)
            ),
            PixelSize {
                width: 1080,
                height: 1920
            }
        );
    }
    #[test]
    fn orient_keeps_already_portrait_pixels() {
        assert_eq!(
            orient_pixels(
                PixelSize {
                    width: 1080,
                    height: 1920
                },
                &rect(1080.0, 1920.0)
            ),
            PixelSize {
                width: 1080,
                height: 1920
            }
        );
    }
    #[test]
    fn orient_retina_frame_in_points() {
        // Retina: frame v bodech je poloviční, orientace se řídí poměrem, ne velikostí.
        assert_eq!(
            orient_pixels(
                PixelSize {
                    width: 3024,
                    height: 1964
                },
                &rect(1512.0, 982.0)
            ),
            PixelSize {
                width: 3024,
                height: 1964
            }
        );
    }
    #[test]
    fn physical_size_zero_is_none() {
        assert_eq!(
            physical_size(
                SizeMm {
                    width: 0.0,
                    height: 0.0
                },
                &rect(1920.0, 1080.0)
            ),
            None
        );
        assert_eq!(
            physical_size(
                SizeMm {
                    width: 531.0,
                    height: 0.0
                },
                &rect(1920.0, 1080.0)
            ),
            None
        );
    }
    #[test]
    fn physical_size_follows_portrait_frame() {
        assert_eq!(
            physical_size(
                SizeMm {
                    width: 531.0,
                    height: 299.0
                },
                &rect(1080.0, 1920.0)
            ),
            Some(SizeMm {
                width: 299.0,
                height: 531.0
            })
        );
    }
    #[test]
    fn rotation_degrees() {
        assert_eq!(Rotation::R0.degrees(), 0);
        assert_eq!(Rotation::R90.degrees(), 90);
        assert_eq!(Rotation::R180.degrees(), 180);
        assert_eq!(Rotation::R270.degrees(), 270);
    }

    #[test]
    fn rotation_from_degrees() {
        assert_eq!(Rotation::from_degrees(0.0), Some(Rotation::R0));
        assert_eq!(Rotation::from_degrees(90.0), Some(Rotation::R90));
        assert_eq!(Rotation::from_degrees(270.0), Some(Rotation::R270));
        assert_eq!(Rotation::from_degrees(45.0), None);
    }
    #[test]
    fn display_without_native_pixels_deserializes() {
        let json = r#"{"system_id":2,"identity":{"vendor":1,"model":2,"serial":3},"name":"Dell",
            "builtin":false,"pixel_size":{"width":1920,"height":1080},
            "frame":{"x":0.0,"y":0.0,"width":1920.0,"height":1080.0},"rotation":"R0",
            "physical_mm":null,"mirror_of":null}"#;
        let d: Display = serde_json::from_str(json).unwrap();
        assert_eq!(d.native_pixels, None);
    }

    #[test]
    fn display_roundtrips_through_json() {
        let d = Display {
            system_id: 1,
            identity: DisplayIdentity {
                vendor: 1552,
                model: 41_000,
                serial: 0,
            },
            name: "Vestavěný displej".into(),
            builtin: true,
            pixel_size: PixelSize {
                width: 3024,
                height: 1964,
            },
            native_pixels: None,
            frame: rect(1512.0, 982.0),
            rotation: Rotation::R0,
            physical_mm: Some(SizeMm {
                width: 302.0,
                height: 196.0,
            }),
            mirror_of: None,
        };
        let json = serde_json::to_string(&d).unwrap();
        assert_eq!(serde_json::from_str::<Display>(&json).unwrap(), d);
    }
}
