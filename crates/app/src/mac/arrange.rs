//! Příkazy okna pro rozestavění displejů (story #28): rozmístění sestavy, náhled obrázku,
//! použití upraveného rozmístění a uložení rámečků monitoru (#29).

use awp_core::adjacency::Side;
use awp_core::arrange::validate_bezels;
use awp_core::bezel::{SideBezels, set_member_bezel};
use awp_core::layout::PhysicalLayout;
use awp_core::library::preview;
use awp_core::setup::Setup;
use awp_core::store::{State, setup_key};
use awp_core::view::{LayoutView, layout_view};
use awp_macos::MainThreadMarker;
use tauri::ipc::Response;
use tauri::{AppHandle, Manager};

use super::AppStore;
use super::cut::{NO_STORE, start_recut};

/// Chyba, když okno posílá rozmístění pro jinou než právě připojenou sestavu.
pub(super) const SETUP_CHANGED: &str = "sestava se mezitím změnila";
/// Chyba náhledu sestavy bez obrázku v knihovně.
const NO_IMAGE: &str = "sestava nemá obrázek v knihovně";

/// Ověří, že rozmístění z okna patří právě připojené sestavě (podle klíče).
pub fn apply_check(current: &Setup, key: &str) -> Result<(), String> {
    if setup_key(&current.id()) == key {
        Ok(())
    } else {
        Err(SETUP_CHANGED.to_string())
    }
}

/// Relativní cesta kopie obrázku sestavy s klíčem `key`; `None` bez záznamu nebo obrázku.
pub fn image_for_key(state: &State, key: &str) -> Option<String> {
    state
        .setups
        .iter()
        .find(|s| setup_key(&s.id) == key)
        .and_then(|s| s.image.clone())
}

/// Právě připojená sestava; čte displeje, takže se volá jen v hlavním vlákně (synchronní
/// příkaz).
pub(super) fn current_displays() -> Result<Setup, String> {
    let mtm = MainThreadMarker::new().ok_or("displeje se čtou jen v hlavním vlákně")?;
    awp_macos::displays(mtm)
        .map(|displays| Setup::from_displays(&displays))
        .map_err(|e| format!("displeje nejde přečíst: {e}"))
}

/// Příkaz pro okno: rozmístění právě připojené sestavy (uložené, jinak odvozené).
#[tauri::command]
pub fn rozmisteni_sestavy(app: AppHandle) -> Result<LayoutView, String> {
    let setup = current_displays()?;
    let store = app.state::<AppStore>();
    let store = store.0.as_ref().ok_or(NO_STORE)?;
    layout_view(store, &setup).map_err(|e| e.to_string())
}

/// Příkaz pro okno: bajty JPEG náhledu obrázku sestavy s klíčem `key`; chybějící náhled
/// vytvoří (mimo hlavní vlákno).
#[tauri::command]
pub async fn nahled_obrazku(app: AppHandle, key: String) -> Result<Response, String> {
    let job = move || {
        let store = app.state::<AppStore>();
        let store = store.0.as_ref().ok_or(NO_STORE)?;
        let state = store.load().map_err(|e| e.to_string())?;
        let image = image_for_key(&state, &key).ok_or(NO_IMAGE)?;
        let path = preview(store, &image).map_err(|e| e.to_string())?;
        std::fs::read(&path)
            .map(Response::new)
            .map_err(|e| format!("náhled {} nejde přečíst: {e}", path.display()))
    };
    tauri::async_runtime::spawn_blocking(job)
        .await
        .map_err(|e| format!("náhled nejde připravit: {e}"))?
}

/// Příkaz pro okno: uloží rozmístění sestavy s klíčem `key` a nakrájí podle něj obrázek
/// (ve vedlejším vlákně, výsledek hlásí stav krájení).
#[tauri::command]
pub fn pouzit_rozmisteni(
    app: AppHandle,
    key: String,
    layout: PhysicalLayout,
) -> Result<(), String> {
    let setup = current_displays()?;
    apply_check(&setup, &key)?;
    start_recut(&app, setup, layout)
}

/// Zapíše rámeček displeje `index` sestavy `setup` na straně `side` (zobrazená orientace)
/// do stavu; ostatní strany zůstanou.
pub fn save_bezels(
    state: &mut State,
    setup: &Setup,
    index: usize,
    side: Side,
    mm: Option<f64>,
) -> Result<(), String> {
    validate_bezels(&SideBezels::default().with_side(side, mm)).map_err(|e| e.to_string())?;
    let member = &setup
        .displays
        .get(index)
        .ok_or_else(|| format!("sestava nemá displej {index}"))?
        .member;
    set_member_bezel(&mut state.monitors, member, side, mm);
    Ok(())
}

/// Příkaz pro okno: uloží rámeček displeje `index` právě připojené sestavy s klíčem `key`
/// na straně `side` a vrátí nové rozmístění sestavy (okno ho použije bez nového načtení).
/// Nekrájí.
#[tauri::command]
pub fn ulozit_ramecek(
    app: AppHandle,
    key: String,
    index: usize,
    side: Side,
    mm: Option<f64>,
) -> Result<LayoutView, String> {
    let setup = current_displays()?;
    apply_check(&setup, &key)?;
    let store = app.state::<AppStore>();
    let store = store.0.as_ref().ok_or(NO_STORE)?;
    store
        .update(|s| save_bezels(s, &setup, index, side, mm))
        .map_err(|e| e.to_string())??;
    layout_view(store, &setup).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use awp_core::adjacency::Side;
    use awp_core::bezel::SideBezels;
    use awp_core::display::{Display, DisplayIdentity, PixelSize, PointRect, Rotation};
    use awp_core::setup::SetupId;
    use awp_core::store::{StoredSetup, setup_key};

    use super::*;

    fn setup(serial: u32) -> Setup {
        Setup::from_displays(&[Display {
            system_id: 1,
            identity: DisplayIdentity {
                vendor: 4268,
                model: 41180,
                serial,
            },
            name: "DELL".to_string(),
            builtin: false,
            pixel_size: PixelSize {
                width: 1920,
                height: 1080,
            },
            native_pixels: None,
            frame: PointRect {
                x: 0.0,
                y: 0.0,
                width: 1920.0,
                height: 1080.0,
            },
            rotation: Rotation::R0,
            physical_mm: None,
            mirror_of: None,
        }])
    }

    fn record(id: SetupId, image: Option<&str>) -> StoredSetup {
        StoredSetup {
            id,
            slices: Vec::new(),
            image: image.map(str::to_string),
            layout: None,
        }
    }

    #[test]
    fn save_bezels_writes_monitor() {
        let mut state = State::default();
        assert_eq!(
            save_bezels(&mut state, &setup(1), 0, Side::Left, Some(8.0)),
            Ok(())
        );
        assert_eq!(state.monitors.len(), 1);
        assert_eq!(state.monitors[0].identity.serial, 1);
        assert_eq!(state.monitors[0].bezels.left, Some(8.0));
    }

    #[test]
    fn save_bezels_keeps_other_sides() {
        let mut state = State::default();
        save_bezels(&mut state, &setup(1), 0, Side::Left, Some(8.0)).unwrap();
        save_bezels(&mut state, &setup(1), 0, Side::Right, Some(9.0)).unwrap();
        assert_eq!(
            state.monitors[0].bezels,
            SideBezels {
                left: Some(8.0),
                right: Some(9.0),
                ..SideBezels::default()
            }
        );
    }

    #[test]
    fn save_bezels_rejects_bad_index() {
        let mut state = State::default();
        assert!(save_bezels(&mut state, &setup(1), 1, Side::Left, Some(8.0)).is_err());
        assert!(state.monitors.is_empty());
    }

    #[test]
    fn save_bezels_rejects_invalid_value() {
        let mut state = State::default();
        assert_eq!(
            save_bezels(&mut state, &setup(1), 0, Side::Left, Some(-1.0)),
            Err("Rámeček musí být číslo od 0 do 1000 mm".to_string())
        );
        assert!(state.monitors.is_empty());
    }

    #[test]
    fn apply_check_accepts_current_setup() {
        let current = setup(1);
        let key = setup_key(&current.id());
        assert_eq!(apply_check(&current, &key), Ok(()));
    }

    #[test]
    fn apply_check_rejects_other_setup() {
        let key = setup_key(&setup(2).id());
        assert_eq!(apply_check(&setup(1), &key), Err(SETUP_CHANGED.to_string()));
    }

    #[test]
    fn image_for_key_finds_record() {
        let state = State {
            setups: vec![
                record(setup(1).id(), Some("library/a.png")),
                record(setup(2).id(), Some("library/b.png")),
            ],
            ..State::default()
        };
        let key = setup_key(&setup(2).id());
        assert_eq!(
            image_for_key(&state, &key).as_deref(),
            Some("library/b.png")
        );
    }

    #[test]
    fn image_for_key_without_image_or_record() {
        let state = State {
            setups: vec![record(setup(1).id(), None)],
            ..State::default()
        };
        assert_eq!(image_for_key(&state, &setup_key(&setup(1).id())), None);
        assert_eq!(image_for_key(&state, &setup_key(&setup(2).id())), None);
    }
}
