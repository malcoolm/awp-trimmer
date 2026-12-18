//! Doladění rozmístění testovacím obrazcem (story #30): okno bez rámečku přes každý
//! displej, stav doladění a příkazy oken. Příkazy jsou synchronní, takže běží v hlavním
//! vlákně stejně jako `refresh` a události oken.

use std::sync::{Mutex, MutexGuard, PoisonError};

use awp_core::display::PointRect;
use awp_core::layout::PhysicalLayout;
use awp_core::setup::Setup;
use awp_core::store::setup_key;
use awp_core::tuning::{Tuning, TuningView};
use awp_core::view::{CutStatus, display_name};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

use super::arrange::{SETUP_CHANGED, apply_check, current_displays};
use super::cut::{BUSY, CutState, start_recut};

/// Událost pro okna doladění po každé změně stavu (bez dat; stav vrátí `stav_doladeni`).
pub const CHANGED_EVENT: &str = "doladeni-zmeneno";
/// Začátek názvu (label) okna doladění; za ním následuje index displeje.
pub const WINDOW_PREFIX: &str = "doladeni-";
/// Chyba, když se doladění spouští podruhé.
const ALREADY_RUNNING: &str = "doladění už běží";
/// Chyba příkazu, který potřebuje běžící doladění.
const NOT_RUNNING: &str = "doladění neběží";
/// Popisek (label) hlavního okna aplikace.
pub(super) const MAIN_WINDOW: &str = "main";

/// Běžící doladění: stav a polohy displejů při zahájení (body, v pořadí `setup.displays`).
struct Session {
    tuning: Tuning,
    frames: Vec<PointRect>,
}

/// Stav doladění; `None`, když neběží.
#[derive(Default)]
pub struct TuningState(Mutex<Option<Session>>);

impl TuningState {
    fn lock(&self) -> MutexGuard<'_, Option<Session>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Zda se sestava od zahájení doladění změnila: jiný klíč, nebo jiné polohy či velikosti
/// displejů (`frames` v pořadí `setup.displays`).
pub fn is_stale(key: &str, frames: &[PointRect], current: &Setup) -> bool {
    setup_key(&current.id()) != key
        || frames.len() != current.displays.len()
        || frames
            .iter()
            .zip(&current.displays)
            .any(|(f, d)| *f != d.display.frame)
}

/// Index displeje, jehož `frame` obsahuje bod `point` (body); když žádný, první displej.
pub fn focus_index(frames: &[PointRect], point: (f64, f64)) -> usize {
    let (x, y) = point;
    frames
        .iter()
        .position(|f| x >= f.x && x < f.x + f.width && y >= f.y && y < f.y + f.height)
        .unwrap_or(0)
}

/// Zda má rozmístění displeje sestavy ve stejném počtu a pořadí; jinak by index okna
/// neodpovídal displeji v rozmístění.
pub fn layout_matches(layout: &PhysicalLayout, setup: &Setup) -> bool {
    layout.displays.len() == setup.displays.len()
        && layout
            .displays
            .iter()
            .zip(&setup.displays)
            .all(|(l, d)| l.member == d.member)
}

/// Pošle oknům doladění oznámení o změně stavu.
fn notify(app: &AppHandle) {
    if let Err(e) = app.emit(CHANGED_EVENT, ()) {
        eprintln!("oznámení změny doladění selhalo: {e}");
    }
}

/// Ukončí doladění: vezme stav (dřív než zavře okna, aby jejich `Destroyed` nerušilo
/// doladění znovu) a zavře všechna okna doladění.
fn close(app: &AppHandle) {
    app.state::<TuningState>().lock().take();
    // `destroy` je asynchronní, okna mohou chvíli dožívat. Nové doladění se ale mezitím
    // spustit nedá: okna doladění zakrývají hlavní okno, odkud se doladění spouští.
    for (label, window) in app.webview_windows() {
        if label.starts_with(WINDOW_PREFIX)
            && let Err(e) = window.destroy()
        {
            eprintln!("zavření okna {label} selhalo: {e}");
        }
    }
}

/// Okno `label` bylo zničené: když je to okno doladění a doladění ještě běží (okno zavřel
/// systém nebo uživatel), doladění se zruší a zavřou se i ostatní okna.
pub fn window_destroyed(app: &AppHandle, label: &str) {
    if label.starts_with(WINDOW_PREFIX) && app.state::<TuningState>().lock().is_some() {
        close(app);
    }
}

/// Zruší doladění, když se sestava od jeho zahájení změnila; `None` (sestavu nejde přečíst)
/// ho zruší vždy. Volá se z `refresh`.
pub fn cancel_if_stale(app: &AppHandle, current: Option<&Setup>) {
    let stale = match (app.state::<TuningState>().lock().as_ref(), current) {
        (None, _) => false,
        (Some(_), None) => true,
        (Some(session), Some(setup)) => is_stale(&session.tuning.key, &session.frames, setup),
    };
    if stale {
        eprintln!("doladění zrušeno: sestava se změnila");
        close(app);
    }
}

/// Střed hlavního okna v bodech; `None` bez hlavního okna nebo když polohu nejde zjistit.
fn main_window_center(app: &AppHandle) -> Option<(f64, f64)> {
    let window = app.get_webview_window(MAIN_WINDOW)?;
    let position = window.outer_position().ok()?;
    let size = window.outer_size().ok()?;
    let scale = window.scale_factor().ok()?;
    Some((
        (f64::from(position.x) + f64::from(size.width) / 2.0) / scale,
        (f64::from(position.y) + f64::from(size.height) / 2.0) / scale,
    ))
}

/// Otevře okno doladění přes displej `index` s polohou a velikostí `frame` (body).
fn open_window(app: &AppHandle, index: usize, frame: &PointRect) -> Result<(), String> {
    let label = format!("{WINDOW_PREFIX}{index}");
    let window = WebviewWindowBuilder::new(
        app,
        label.clone(),
        WebviewUrl::App(format!("index.html?doladeni={index}").into()),
    )
    .decorations(false)
    .resizable(false)
    .shadow(false)
    .always_on_top(true)
    .position(frame.x, frame.y)
    .inner_size(frame.width, frame.height)
    .build()
    .map_err(|e| format!("okno doladění nejde otevřít: {e}"))?;
    check_geometry(&window, &label, frame);
    Ok(())
}

/// Zda se okno o poloze `x`, `y` a velikosti `w`×`h` (body) shoduje s `frame` na 1 bod.
pub fn geometry_matches(x: f64, y: f64, w: f64, h: f64, frame: &PointRect) -> bool {
    [
        (x, frame.x),
        (y, frame.y),
        (w, frame.width),
        (h, frame.height),
    ]
    .iter()
    .all(|(a, b)| (a - b).abs() <= 1.0)
}

/// Zapíše do logu, když okno doladění nepokrývá přesně svůj displej.
fn check_geometry(window: &tauri::WebviewWindow, label: &str, frame: &PointRect) {
    let (Ok(position), Ok(size), Ok(scale)) = (
        window.outer_position(),
        window.outer_size(),
        window.scale_factor(),
    ) else {
        return;
    };
    let (x, y) = (f64::from(position.x) / scale, f64::from(position.y) / scale);
    let (w, h) = (
        f64::from(size.width) / scale,
        f64::from(size.height) / scale,
    );
    if !geometry_matches(x, y, w, h, frame) {
        eprintln!(
            "doladění: okno {label} leží na {x},{y} {w}×{h} místo {},{} {}×{}",
            frame.x, frame.y, frame.width, frame.height
        );
    }
}

/// Příkaz pro hlavní okno: zahájí doladění rozmístění `layout` právě připojené sestavy
/// s klíčem `key` a otevře okno přes každý displej.
#[tauri::command]
pub fn zahajit_doladeni(app: AppHandle, key: String, layout: PhysicalLayout) -> Result<(), String> {
    let setup = current_displays()?;
    apply_check(&setup, &key)?;
    if !layout_matches(&layout, &setup) {
        return Err(SETUP_CHANGED.to_string());
    }
    if app.state::<CutState>().get() == CutStatus::Busy {
        return Err(BUSY.to_string());
    }
    let frames: Vec<PointRect> = setup.displays.iter().map(|d| d.display.frame).collect();
    {
        let state = app.state::<TuningState>();
        let mut session = state.lock();
        if session.is_some() {
            return Err(ALREADY_RUNNING.to_string());
        }
        let names = setup
            .displays
            .iter()
            .map(|d| display_name(&d.display.name))
            .collect();
        *session = Some(Session {
            tuning: Tuning::new(key, names, layout),
            frames: frames.clone(),
        });
    }
    for (index, frame) in frames.iter().enumerate() {
        if let Err(e) = open_window(&app, index, frame) {
            close(&app);
            return Err(e);
        }
    }
    let focus = main_window_center(&app).map_or(0, |center| focus_index(&frames, center));
    if let Some(window) = app.get_webview_window(&format!("{WINDOW_PREFIX}{focus}"))
        && let Err(e) = window.set_focus()
    {
        eprintln!("okno doladění nejde aktivovat: {e}");
    }
    Ok(())
}

/// Příkaz pro okna doladění: stav doladění; `None`, když neběží.
#[tauri::command]
pub fn stav_doladeni(state: State<TuningState>) -> Option<TuningView> {
    state.lock().as_ref().map(|session| session.tuning.view())
}

/// Změní běžící doladění funkcí `change` a oznámí to oknům; bez doladění nedělá nic.
fn update(app: &AppHandle, change: impl FnOnce(&mut Tuning)) {
    let changed = match app.state::<TuningState>().lock().as_mut() {
        Some(session) => {
            change(&mut session.tuning);
            true
        }
        None => false,
    };
    if changed {
        notify(app);
    }
}

/// Příkaz pro okna doladění: vybere displej `index`, jehož obrazec se bude posouvat.
#[tauri::command]
pub fn doladeni_vybrat(app: AppHandle, index: usize) {
    update(&app, |tuning| tuning.select(index));
}

/// Příkaz pro okna doladění: posune obrazec na vybraném displeji o (`dx`, `dy`) mm.
#[tauri::command]
pub fn doladeni_posun(app: AppHandle, dx: f64, dy: f64) {
    update(&app, |tuning| tuning.nudge_pattern(dx, dy));
}

/// Uloží chybu potvrzení do běžícího doladění a oznámí to oknům.
fn report_error(app: &AppHandle, text: &str) {
    let error = format!("Rozmístění nejde uložit: {text}");
    update(app, |tuning| tuning.error = Some(error));
}

/// Příkaz pro okna doladění: uloží doladěné rozmístění, nakrájí podle něj obrázek a zavře
/// okna. Chyby rozmístění, čtení displejů a krájení ukáže v oknech (doladění běží dál); když se sestava
/// mezitím změnila, doladění zruší.
#[tauri::command]
pub fn doladeni_potvrdit(app: AppHandle) -> Result<(), String> {
    let confirmed = {
        let state = app.state::<TuningState>();
        let mut session = state.lock();
        let session = session.as_mut().ok_or(NOT_RUNNING)?;
        // Chyba z předchozího pokusu se smaže, než se uloží nový výsledek.
        session.tuning.error = None;
        session
            .tuning
            .confirmable()
            .map(|layout| (layout, session.tuning.key.clone(), session.frames.clone()))
    };
    let (layout, key, frames) = match confirmed {
        Ok(confirmed) => confirmed,
        Err(e) => {
            report_error(&app, &e.to_string());
            return Ok(());
        }
    };
    let setup = match current_displays() {
        Ok(setup) => setup,
        Err(e) => {
            report_error(&app, &e);
            return Ok(());
        }
    };
    if is_stale(&key, &frames, &setup) {
        close(&app);
        return Err(SETUP_CHANGED.to_string());
    }
    match start_recut(&app, setup, layout) {
        Ok(()) => close(&app),
        Err(e) => report_error(&app, &e),
    }
    Ok(())
}

/// Příkaz pro okna doladění: zruší doladění bez uložení a zavře okna.
#[tauri::command]
pub fn doladeni_zrusit(app: AppHandle) {
    close(&app);
}

#[cfg(test)]
mod tests {
    use awp_core::display::{Display, DisplayIdentity, PixelSize, PointRect, Rotation};
    use awp_core::layout::{LayoutDisplay, RectMm};
    use awp_core::setup::Setup;
    use awp_core::store::setup_key;

    use super::*;

    fn rect(x: f64, width: f64) -> PointRect {
        PointRect {
            x,
            y: 0.0,
            width,
            height: 1080.0,
        }
    }

    fn display(system_id: u32, serial: u32, frame: PointRect) -> Display {
        Display {
            system_id,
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
            frame,
            rotation: Rotation::R0,
            physical_mm: None,
            mirror_of: None,
        }
    }

    fn setup(serials: [u32; 2], second_width: f64) -> Setup {
        Setup::from_displays(&[
            display(1, serials[0], rect(0.0, 1920.0)),
            display(2, serials[1], rect(1920.0, second_width)),
        ])
    }

    fn frames(setup: &Setup) -> Vec<PointRect> {
        setup.displays.iter().map(|d| d.display.frame).collect()
    }

    #[test]
    fn stale_when_key_changes() {
        let current = setup([1, 2], 1920.0);
        let other = setup([1, 3], 1920.0);
        let key = setup_key(&other.id());
        assert!(is_stale(&key, &frames(&current), &current));
    }

    #[test]
    fn stale_when_frame_changes() {
        let current = setup([1, 2], 1920.0);
        let before = setup([1, 2], 2560.0);
        let key = setup_key(&current.id());
        assert!(is_stale(&key, &frames(&before), &current));
    }

    #[test]
    fn not_stale_for_same_setup() {
        let current = setup([1, 2], 1920.0);
        let key = setup_key(&current.id());
        assert!(!is_stale(&key, &frames(&current), &current));
    }

    fn layout(setup: &Setup) -> PhysicalLayout {
        PhysicalLayout {
            displays: setup
                .displays
                .iter()
                .map(|d| LayoutDisplay {
                    member: d.member.clone(),
                    rect: RectMm {
                        x: 0.0,
                        y: 0.0,
                        width: 500.0,
                        height: 300.0,
                    },
                })
                .collect(),
        }
    }

    #[test]
    fn layout_matches_same_members() {
        let current = setup([1, 2], 1920.0);
        assert!(layout_matches(&layout(&current), &current));
    }

    #[test]
    fn layout_matches_rejects_other_count() {
        let current = setup([1, 2], 1920.0);
        let mut other = layout(&current);
        other.displays.pop();
        assert!(!layout_matches(&other, &current));
    }

    #[test]
    fn layout_matches_rejects_other_order() {
        let current = setup([1, 2], 1920.0);
        let mut other = layout(&current);
        other.displays.reverse();
        assert!(!layout_matches(&other, &current));
    }

    #[test]
    fn geometry_matches_within_one_point() {
        let frame = rect(1920.0, 1920.0);
        assert!(geometry_matches(1920.5, 0.0, 1920.0, 1080.9, &frame));
        assert!(!geometry_matches(1900.0, 0.0, 1920.0, 1080.0, &frame));
    }

    #[test]
    fn focus_index_finds_frame() {
        let frames = [rect(0.0, 1920.0), rect(1920.0, 1920.0)];
        assert_eq!(focus_index(&frames, (2000.0, 500.0)), 1);
    }

    #[test]
    fn focus_index_defaults_to_first() {
        let frames = [rect(0.0, 1920.0), rect(1920.0, 1920.0)];
        assert_eq!(focus_index(&frames, (5000.0, 500.0)), 0);
    }
}
