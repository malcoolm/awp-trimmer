//! Nastavení uložených řezů aktuální sestavě.

use std::path::Path;

use awp_core::setup::Setup;
use awp_core::store::Store;
use awp_core::view::{SetupView, setup_view};
use awp_macos::MainThreadMarker;

/// Výsledek pokusu nastavit uložené řezy sestavě.
#[derive(Debug, PartialEq)]
pub enum Applied {
    /// Řezy jsou nastavené všem displejům sestavy.
    Set,
    /// Sestava nemá uložené řezy; pozadí se nemění.
    Unknown,
    /// Stav aplikace nejde přečíst (nebo úložiště nejde najít); pozadí se nemění.
    Unreadable(String),
    /// Sestava je známá, ale řezy nejde nastavit (chybí, nesedí, `set_wallpaper` selhal).
    Failed(String),
}

impl Applied {
    /// Zda je sestava známá: má uložené řezy (i když je nejde nastavit). Nečitelný stav
    /// znamená neznámou sestavu (spec).
    pub fn known(&self) -> bool {
        matches!(self, Applied::Set | Applied::Failed(_))
    }
}

/// Nastaví uložené řezy sestavě přes `set`. Řezy se hledají vše, nebo nic; chyba `set`
/// u jednoho displeje ostatní nezastaví. Chyby vypíše na stderr.
pub fn apply_with(
    store: &Store,
    setup: &Setup,
    mut set: impl FnMut(u32, &Path) -> Result<(), String>,
) -> Applied {
    let state = match store.load() {
        Ok(state) => state,
        Err(e) => {
            let text = e.to_string();
            eprintln!("stav aplikace nejde přečíst, pozadí se nemění: {text}");
            return Applied::Unreadable(text);
        }
    };
    let Some(stored) = state.find(&setup.id()) else {
        return Applied::Unknown;
    };
    let assignments = match store.assignments(setup, stored) {
        Ok(assignments) => assignments,
        Err(e) => {
            let text = e.to_string();
            eprintln!("řezy sestavy nejde nastavit, pozadí se nemění: {text}");
            return Applied::Failed(text);
        }
    };
    let errors: Vec<String> = assignments
        .iter()
        .filter_map(|a| {
            set(a.system_id, &a.path).err().map(|e| {
                let text = format!("pozadí displeje {} nejde nastavit: {e}", a.system_id);
                eprintln!("{text}");
                text
            })
        })
        .collect();
    if errors.is_empty() {
        Applied::Set
    } else {
        Applied::Failed(errors.join("; "))
    }
}

/// Přečte sestavu, nastaví její uložené řezy a vrátí pohled pro UI (s `known`).
/// Chybu čtení displejů vypíše na stderr a vrátí jako text.
pub fn sync(mtm: MainThreadMarker, store: Option<&Store>) -> Result<SetupView, String> {
    let displays = awp_macos::displays(mtm).map_err(|e| {
        let text = e.to_string();
        eprintln!("čtení displejů selhalo: {text}");
        text
    })?;
    let setup = Setup::from_displays(&displays);
    let applied = match store {
        Some(store) => apply_with(store, &setup, |id, path| {
            awp_macos::set_wallpaper(mtm, id, path).map_err(|e| e.to_string())
        }),
        None => {
            let text = "úložiště nejde najít".to_string();
            eprintln!("{text}, pozadí se nemění");
            Applied::Unreadable(text)
        }
    };
    let mut view = setup_view(&setup);
    match &applied {
        Applied::Set => eprintln!("pozadí sestavy {} nastaveno", view.name),
        Applied::Unknown => eprintln!("sestava {} je nová, pozadí se nemění", view.name),
        Applied::Unreadable(_) | Applied::Failed(_) => {}
    }
    view.known = applied.known();
    view.problem = match applied {
        Applied::Failed(text) => Some(text),
        _ => None,
    };
    Ok(view)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    use awp_core::display::{Display, DisplayIdentity, PixelSize, PointRect, Rotation};
    use awp_core::store::{State, StoredSetup, StoredSlice};

    fn display(system_id: u32, serial: u32, builtin: bool, px: (u32, u32)) -> Display {
        Display {
            system_id,
            identity: DisplayIdentity {
                vendor: 4268,
                model: 41180,
                serial,
            },
            name: format!("Displej {system_id}"),
            builtin,
            pixel_size: PixelSize {
                width: px.0,
                height: px.1,
            },
            native_pixels: None,
            frame: PointRect {
                x: f64::from(system_id) * 2000.0,
                y: 0.0,
                width: f64::from(px.0),
                height: f64::from(px.1),
            },
            rotation: Rotation::R0,
            physical_mm: None,
            mirror_of: None,
        }
    }

    /// Notebook a dva monitory.
    fn three_displays() -> Setup {
        Setup::from_displays(&[
            display(1, 100, true, (3024, 1964)),
            display(2, 200, false, (1920, 1080)),
            display(3, 300, false, (1920, 1080)),
        ])
    }

    /// Uloží sestavu se všemi řezy (soubory existují) a vrátí úložiště.
    fn stored(root: PathBuf, setup: &Setup) -> Store {
        let store = Store::new(root);
        store.ensure_setup_dir(&setup.id()).unwrap();
        let slices = setup
            .displays
            .iter()
            .enumerate()
            .map(|(i, sd)| {
                let file = Store::slice_file(&setup.id(), 1, i);
                std::fs::write(store.absolute(&file), b"png").unwrap();
                StoredSlice {
                    member: sd.member.clone(),
                    file,
                    pixel_size: sd.display.pixel_size,
                }
            })
            .collect();
        let mut state = State::default();
        state.record(StoredSetup {
            id: setup.id(),
            slices,
        });
        store.save(&state).unwrap();
        store
    }

    #[test]
    fn apply_known_setup_sets_all() {
        let dir = tempfile::tempdir().unwrap();
        let setup = three_displays();
        let store = stored(dir.path().to_path_buf(), &setup);
        let mut calls = Vec::new();
        let applied = apply_with(&store, &setup, |id, path| {
            calls.push((id, path.to_path_buf()));
            Ok(())
        });
        assert_eq!(applied, Applied::Set);
        let expected: Vec<(u32, PathBuf)> = setup
            .displays
            .iter()
            .enumerate()
            .map(|(i, sd)| {
                let file = Store::slice_file(&setup.id(), 1, i);
                (sd.display.system_id, store.absolute(&file))
            })
            .collect();
        assert_eq!(calls, expected);
    }

    #[test]
    fn applied_known_rule() {
        assert!(Applied::Set.known());
        assert!(Applied::Failed("x".to_string()).known());
        assert!(!Applied::Unknown.known());
        assert!(!Applied::Unreadable("x".to_string()).known());
    }

    #[test]
    fn apply_unknown_setup() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let mut called = false;
        let applied = apply_with(&store, &three_displays(), |_, _| {
            called = true;
            Ok(())
        });
        assert_eq!(applied, Applied::Unknown);
        assert!(!called);
    }

    #[test]
    fn apply_with_corrupt_state_keeps_wallpaper() {
        let dir = tempfile::tempdir().unwrap();
        let state_file = dir.path().join("state.json");
        std::fs::write(&state_file, "{").unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let mut called = false;
        let applied = apply_with(&store, &three_displays(), |_, _| {
            called = true;
            Ok(())
        });
        assert!(matches!(applied, Applied::Unreadable(_)), "{applied:?}");
        assert!(!called);
        assert_eq!(std::fs::read_to_string(&state_file).unwrap(), "{");
    }

    #[test]
    fn apply_missing_file_fails() {
        let dir = tempfile::tempdir().unwrap();
        let setup = three_displays();
        let store = stored(dir.path().to_path_buf(), &setup);
        std::fs::remove_file(store.absolute(&Store::slice_file(&setup.id(), 1, 1))).unwrap();
        let mut called = false;
        let applied = apply_with(&store, &setup, |_, _| {
            called = true;
            Ok(())
        });
        assert!(matches!(applied, Applied::Failed(_)), "{applied:?}");
        assert!(!called);
    }

    #[test]
    fn apply_setter_error_continues() {
        let dir = tempfile::tempdir().unwrap();
        let setup = three_displays();
        let store = stored(dir.path().to_path_buf(), &setup);
        let first = setup.displays[0].display.system_id;
        let mut calls = Vec::new();
        let applied = apply_with(&store, &setup, |id, _| {
            calls.push(id);
            if id == first {
                Err("obrazovka nenalezena".to_string())
            } else {
                Ok(())
            }
        });
        assert_eq!(calls.len(), 3);
        match applied {
            Applied::Failed(text) => assert!(text.contains("obrazovka nenalezena"), "{text}"),
            other => panic!("čekal jsem Failed, je {other:?}"),
        }
    }
}
