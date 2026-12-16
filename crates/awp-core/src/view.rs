//! Serializovatelný pohled na aktuální sestavu a její název pro zobrazení v uživatelském rozhraní.

use serde::{Deserialize, Serialize};

use crate::display::{PixelSize, Rotation, SizeMm};
use crate::setup::Setup;
use crate::size::display_size_mm;

/// Název displeje bez názvu.
const UNKNOWN_MONITOR: &str = "Neznámý monitor";
/// Název sestavy bez displejů.
const NO_DISPLAY: &str = "Žádný displej";

/// Jeden displej sestavy tak, jak ho vidí uživatelské rozhraní.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayView {
    pub name: String,
    pub builtin: bool,
    pub pixel_size: PixelSize,
    pub rotation: Rotation,
    pub size_mm: SizeMm,
}

/// Sestava s čitelným názvem a displeji v pořadí sestavy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetupView {
    pub name: String,
    pub displays: Vec<DisplayView>,
    /// Zda je sestava známá (má uložené řezy); `setup_view` vrací `false`, vyplní aplikace.
    pub known: bool,
    /// Proč pozadí sestavy nejde nastavit; `setup_view` vrací `None`, vyplní aplikace.
    pub problem: Option<String>,
}

/// Stav krájení obrázku z menu, sdílený s uživatelským rozhraním.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CutStatus {
    /// Nic neběží a není co hlásit.
    Idle,
    /// Panel pro výběr obrázku je otevřený nebo krájení běží.
    Busy,
    /// Krájení skončilo uložením řezů.
    Done {
        /// Název sestavy, pro kterou se krájelo.
        setup: String,
        /// Zda je to právě připojená sestava.
        current: bool,
        /// Hotové texty upozornění (například nízké rozlišení).
        warnings: Vec<String>,
        /// Proč se pozadí nepodařilo nastavit.
        problem: Option<String>,
    },
    /// Krájení selhalo; text je důvod.
    Failed(String),
}

/// Název displeje pro zobrazení: oříznutý, prázdný se nahradí „Neznámý monitor“.
pub(crate) fn display_name(name: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        UNKNOWN_MONITOR.to_string()
    } else {
        name.to_string()
    }
}

/// Čitelný název sestavy: nejdřív externí displeje, pak vestavěné (každá skupina v pořadí
/// sestavy); shodné názvy se sloučí v pořadí prvního výskytu („2× DELL“) a spojí se „ + “.
pub fn setup_name(setup: &Setup) -> String {
    let externals = setup.displays.iter().filter(|d| !d.display.builtin);
    let builtins = setup.displays.iter().filter(|d| d.display.builtin);
    let mut groups: Vec<(String, usize)> = Vec::new();
    for d in externals.chain(builtins) {
        let name = display_name(&d.display.name);
        match groups.iter_mut().find(|(n, _)| *n == name) {
            Some((_, count)) => *count += 1,
            None => groups.push((name, 1)),
        }
    }
    if groups.is_empty() {
        return NO_DISPLAY.to_string();
    }
    groups
        .iter()
        .map(|(name, count)| {
            if *count > 1 {
                format!("{count}× {name}")
            } else {
                name.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

/// Pohled na sestavu pro uživatelské rozhraní.
pub fn setup_view(setup: &Setup) -> SetupView {
    SetupView {
        name: setup_name(setup),
        displays: setup
            .displays
            .iter()
            .map(|d| DisplayView {
                name: display_name(&d.display.name),
                builtin: d.display.builtin,
                pixel_size: d.display.pixel_size,
                rotation: d.display.rotation,
                size_mm: display_size_mm(&d.display, None),
            })
            .collect(),
        known: false,
        problem: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::Display;
    use crate::fixtures::{DELL_L, DELL_R, dell, notebook, verified_displays, verified_setup};

    fn named(mut d: Display, name: &str) -> Display {
        d.name = name.to_string();
        d
    }

    #[test]
    fn verified_setup_name() {
        let displays: Vec<Display> = verified_displays()
            .into_iter()
            .map(|d| {
                let name = if d.builtin {
                    "Vestavěný displej"
                } else {
                    "DELL P2419H"
                };
                named(d, name)
            })
            .collect();
        let setup = Setup::from_displays(&displays);
        assert_eq!(setup_name(&setup), "2× DELL P2419H + Vestavěný displej");
    }

    #[test]
    fn different_monitors_in_setup_order() {
        let setup = Setup::from_displays(&[
            named(dell(2, DELL_L, 0.0, 0.0), "A"),
            named(dell(3, DELL_R, 1920.0, 0.0), "B"),
        ]);
        assert_eq!(setup_name(&setup), "A + B");
    }

    #[test]
    fn builtin_is_last() {
        let setup = Setup::from_displays(&[
            named(notebook((0.0, 0.0, 1512.0, 982.0)), "Vestavěný displej"),
            named(dell(2, DELL_L, 0.0, -1080.0), "DELL"),
        ]);
        assert!(setup.displays[0].display.builtin);
        assert_eq!(setup_name(&setup), "DELL + Vestavěný displej");
    }

    #[test]
    fn empty_name_is_unknown_monitor() {
        for name in ["", "   "] {
            let setup = Setup::from_displays(&[named(dell(2, DELL_L, 0.0, 0.0), name)]);
            assert_eq!(setup_name(&setup), "Neznámý monitor");
            assert_eq!(setup_view(&setup).displays[0].name, "Neznámý monitor");
        }
    }

    #[test]
    fn no_displays() {
        let setup = Setup::from_displays(&[]);
        assert_eq!(setup_name(&setup), "Žádný displej");
        assert!(setup_view(&setup).displays.is_empty());
    }

    #[test]
    fn mirrored_group_counts_once() {
        let mut left = named(dell(2, DELL_L, 0.0, 0.0), "DELL P2419H");
        left.mirror_of = Some(3);
        let right = named(dell(3, DELL_R, 0.0, 0.0), "DELL P2419H");
        let setup = Setup::from_displays(&[left, right]);
        let view = setup_view(&setup);
        assert_eq!(view.name, "DELL P2419H");
        assert_eq!(view.displays.len(), 1);
    }

    #[test]
    fn view_lists_displays() {
        let setup = verified_setup();
        let view = setup_view(&setup);
        assert!(!view.known);
        assert_eq!(view.problem, None);
        assert_eq!(view.displays.len(), 3);
        for (v, d) in view.displays.iter().zip(&setup.displays) {
            assert_eq!(v.builtin, d.display.builtin);
            assert_eq!(v.pixel_size, d.display.pixel_size);
        }
        let book = &view.displays[0];
        let source = &setup.displays[0].display;
        assert!(book.builtin);
        assert_eq!(book.rotation, Rotation::R0);
        assert_eq!(
            book.pixel_size,
            PixelSize {
                width: 3024,
                height: 1964
            }
        );
        assert_eq!(book.size_mm, display_size_mm(source, None));
    }

    #[test]
    fn view_roundtrips_json() {
        let view = setup_view(&verified_setup());
        assert!(!view.known);
        let json = serde_json::to_string(&view).unwrap();
        let back: SetupView = serde_json::from_str(&json).unwrap();
        assert_eq!(back, view);
    }
}
