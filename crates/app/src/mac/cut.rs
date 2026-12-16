//! Krájení obrázku z menu a z okna: výběr souboru, krájení ve vedlejším vlákně, stav, podoba
//! položky menu a rozhodnutí o otevření okna.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use awp_core::cut::{CutResult, DEFAULT_GAP_MM, cut_for_setup};
use awp_core::setup::{Setup, SetupId};
use awp_core::view::{CutStatus, SetupView, setup_name};
use awp_macos::MainThreadMarker;
use tauri::{AppHandle, Emitter, Manager, State};

use super::AppStore;
use super::current::CurrentSetup;
use super::tray::{TrayMenu, open_window};
use super::watch::refresh;

/// Text položky, když se dá vybrat obrázek.
const PICK_LABEL: &str = "Vybrat obrázek…";
/// Text položky během panelu a krájení.
const BUSY_LABEL: &str = "Krájím…";
/// Událost pro okno po každé změně stavu krájení (bez dat; stav vrátí `stav_krajeni`).
const CHANGED_EVENT: &str = "krajeni-zmeneno";
/// Název filtru v panelu pro výběr souboru.
const FILTER_NAME: &str = "Obrázky";
/// Přípony obrázků v panelu pro výběr souboru.
const IMAGE_EXTENSIONS: [&str; 4] = ["jpg", "jpeg", "png", "webp"];
/// Chyba, když panel pro výběr obrázku nejde otevřít.
const PANEL_FAILED: &str = "panel pro výběr obrázku nejde otevřít";
/// Chyba, když adresář úložiště nejde zjistit.
const NO_STORE: &str = "úložiště aplikace nejde najít";

/// Upozornění na nízké rozlišení: obrázek se pro displej zvětší `magnification`×.
pub fn warning_text(name: &str, magnification: f64) -> String {
    let factor = format!("{magnification:.1}").replace('.', ",");
    format!("Obrázek je pro displej {name} malý, zvětší se {factor}×.")
}

/// Text a aktivita položky menu podle stavu: během panelu a krájení neaktivní.
pub fn menu_item(status: &CutStatus) -> (&'static str, bool) {
    match status {
        CutStatus::Busy => (BUSY_LABEL, false),
        _ => (PICK_LABEL, true),
    }
}

/// Zda se má po krájení z menu otevřít okno: při selhání, nebo když se krájelo pro právě
/// připojenou sestavu a je co hlásit (upozornění či problém s pozadím).
pub fn opens_window(status: &CutStatus) -> bool {
    match status {
        CutStatus::Failed(_) => true,
        CutStatus::Done {
            current,
            warnings,
            problem,
            ..
        } => *current && (problem.is_some() || !warnings.is_empty()),
        _ => false,
    }
}

/// Výsledný stav úspěšného krájení pro sestavu `setup` (název). `current_id` je id právě
/// připojené sestavy a `current` její pohled po `refresh`; když displeje nejde přečíst
/// (`Err`), bere se krájení jako pro aktuální sestavu a text chyby je problém.
pub fn done_status(
    setup: String,
    result: &CutResult,
    current_id: Option<&SetupId>,
    current: &Result<SetupView, String>,
) -> CutStatus {
    let warnings = result
        .low_resolution
        .iter()
        .map(|low| warning_text(&low.name, low.magnification))
        .collect();
    let (current, problem) = match current {
        Ok(view) => (current_id == Some(&result.setup_id), view.problem.clone()),
        Err(text) => (true, Some(text.clone())),
    };
    CutStatus::Done {
        setup,
        current,
        warnings,
        problem,
    }
}

/// Aktuální a předchozí stav pod jedním zámkem, aby byly změny atomické.
struct Inner {
    status: CutStatus,
    previous: CutStatus,
}

/// Stav krájení sdílený mezi hlavním vláknem a vláknem krájení.
pub struct CutState(Mutex<Inner>);

impl Default for CutState {
    fn default() -> Self {
        Self(Mutex::new(Inner {
            status: CutStatus::Idle,
            previous: CutStatus::Idle,
        }))
    }
}

impl CutState {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Přejde na `Busy` a uloží předchozí stav; `false`, když už `Busy` je.
    pub fn try_begin(&self) -> bool {
        let mut inner = self.lock();
        if inner.status == CutStatus::Busy {
            return false;
        }
        inner.previous = std::mem::replace(&mut inner.status, CutStatus::Busy);
        true
    }

    /// Zrušený výběr: vrátí stav před `try_begin`; mimo `Busy` nedělá nic.
    pub fn cancel(&self) {
        let mut inner = self.lock();
        if inner.status == CutStatus::Busy {
            inner.status = inner.previous.clone();
        }
    }

    /// Krájení skončilo: nastaví výsledný stav. Smí se volat jen po úspěšném `try_begin`,
    /// z vlákna, které krájení vlastní (stav je tedy `Busy`).
    pub fn finish(&self, status: CutStatus) {
        let mut inner = self.lock();
        debug_assert!(
            inner.status == CutStatus::Busy,
            "finish se volá jen po úspěšném try_begin"
        );
        inner.status = status;
    }

    /// Kopie aktuálního stavu.
    pub fn get(&self) -> CutStatus {
        self.lock().status.clone()
    }
}

/// Příkaz pro UI: otevře panel pro výběr obrázku a nakrájí ho. Během krájení nic neudělá.
#[tauri::command]
pub fn vybrat_obrazek(app: AppHandle) {
    pick_and_cut(&app, false);
}

/// Příkaz pro UI: vrátí stav krájení. Jen čte stav.
#[tauri::command]
pub fn stav_krajeni(state: State<CutState>) -> CutStatus {
    state.get()
}

/// Otevře panel pro výběr obrázku a vybraný obrázek nakrájí pro aktuální sestavu (ve
/// vedlejším vlákně). Během panelu a krájení je stav `Busy`; další volání nic neudělá.
/// `from_menu`: po skončení s chybou nebo upozorněním se otevře okno. Volá se v hlavním
/// vlákně (událost menu, synchronní příkaz).
pub fn pick_and_cut(app: &AppHandle, from_menu: bool) {
    if !app.state::<CutState>().try_begin() {
        return;
    }
    changed(app);
    // Aplikace běží jako „Accessory“ (bez Docku) a po kliknutí do menu v liště není aktivní;
    // bez aktivace by panel nepřijímal klávesnici.
    match MainThreadMarker::new() {
        Some(mtm) => awp_macos::activate_app(mtm),
        None => eprintln!("výběr obrázku nepřišel v hlavním vlákně, aplikace se neaktivuje"),
    }
    // Panel je samostatný modální (`runModal`, bez sheetu na skrytém okně). Synchronní
    // `rfd::FileDialog` z vedlejšího vlákna ho spustí v hlavním vlákně přes GCD, tedy mimo
    // obsluhu událostí tao; ta tak během panelu běží dál a nic se nezanoří do zamčené obsluhy.
    let handle = app.clone();
    let spawned = std::thread::Builder::new()
        .name("vyber-obrazku".to_string())
        .spawn(move || {
            // `catch_unwind` zachytí jen paniku v tomto vlákně (např. rfd odmítne prostředí bez
            // běžící aplikace). Panika v bloku, který rfd spustí v hlavním vlákně (třeba
            // `URL().unwrap()` při čtení výsledku), projde přes `extern "C"` volání GCD
            // a ukončí aplikaci; tu zachytit nejde.
            let picked = catch_unwind(|| {
                rfd::FileDialog::new()
                    .add_filter(FILTER_NAME, &IMAGE_EXTENSIONS)
                    .pick_file()
            });
            // Od potvrzení výběru musí každá cesta skončit `finish`, jinak by položka menu
            // zůstala „Krájím…“.
            match picked {
                Ok(Some(path)) => prepare(&handle, path, from_menu),
                Ok(None) => {
                    handle.state::<CutState>().cancel();
                    changed(&handle);
                }
                Err(_) => finish(
                    &handle,
                    CutStatus::Failed(PANEL_FAILED.to_string()),
                    from_menu,
                ),
            }
        });
    if let Err(e) = spawned {
        let status = CutStatus::Failed(format!("{PANEL_FAILED}: {e}"));
        finish(app, status, from_menu);
    }
}

/// V hlavním vlákně přečte displeje a sestavu a spustí krájení ve vedlejším vlákně.
fn prepare(app: &AppHandle, path: PathBuf, from_menu: bool) {
    let handle = app.clone();
    let result = app.run_on_main_thread(move || {
        let mtm = MainThreadMarker::new().expect("run_on_main_thread běží v hlavním vlákně");
        match awp_macos::displays(mtm) {
            Ok(displays) => spawn_cut(&handle, Setup::from_displays(&displays), path, from_menu),
            Err(e) => {
                let status = CutStatus::Failed(format!("displeje nejde přečíst: {e}"));
                finish(&handle, status, from_menu);
            }
        }
    });
    if let Err(e) = result {
        let status = CutStatus::Failed(format!("krájení nejde naplánovat: {e}"));
        finish(app, status, from_menu);
    }
}

/// Nakrájí obrázek ve vedlejším vlákně a výsledek předá do hlavního vlákna.
fn spawn_cut(app: &AppHandle, setup: Setup, path: PathBuf, from_menu: bool) {
    let handle = app.clone();
    let spawned = std::thread::Builder::new()
        .name("krajeni".to_string())
        .spawn(move || {
            let result = match &handle.state::<AppStore>().0 {
                // Panika při krájení (třeba v dekodéru obrázku) nesmí nechat stav `Busy`.
                Some(store) => match catch_unwind(AssertUnwindSafe(|| {
                    cut_for_setup(store, &setup, &path, DEFAULT_GAP_MM)
                })) {
                    Ok(result) => result.map_err(|e| e.to_string()),
                    Err(_) => Err("krájení skončilo nečekanou chybou".to_string()),
                },
                None => Err(NO_STORE.to_string()),
            };
            let main = handle.clone();
            let scheduled = handle.run_on_main_thread(move || {
                let mtm =
                    MainThreadMarker::new().expect("run_on_main_thread běží v hlavním vlákně");
                complete(&main, mtm, &setup, result, from_menu);
            });
            if let Err(e) = scheduled {
                let status = CutStatus::Failed(format!("výsledek krájení nejde předat: {e}"));
                finish(&handle, status, from_menu);
            }
        });
    if let Err(e) = spawned {
        let status = CutStatus::Failed(format!("krájení nejde spustit: {e}"));
        finish(app, status, from_menu);
    }
}

/// V hlavním vlákně dokončí krájení: po úspěchu nastaví pozadí přes `refresh`, smaže staré
/// řezy nakrájené sestavy a sestaví výsledný stav.
fn complete(
    app: &AppHandle,
    mtm: MainThreadMarker,
    setup: &Setup,
    result: Result<CutResult, String>,
    from_menu: bool,
) {
    let cut = match result {
        Ok(cut) => cut,
        Err(text) => return finish(app, CutStatus::Failed(text), from_menu),
    };
    let current_id = refresh(app, mtm);
    if let Some(store) = &app.state::<AppStore>().0 {
        store.prune(&cut.setup_id, cut.run);
    }
    let current = app
        .state::<CurrentSetup>()
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let status = done_status(setup_name(setup), &cut, current_id.as_ref(), &current);
    finish(app, status, from_menu);
}

/// Zapíše výsledek krájení, chybu vypíše na stderr, obnoví menu, oznámí změnu oknu a při
/// krájení z menu případně otevře okno.
fn finish(app: &AppHandle, status: CutStatus, from_menu: bool) {
    if let CutStatus::Failed(text) = &status {
        eprintln!("krájení selhalo: {text}");
    }
    let open = from_menu && opens_window(&status);
    app.state::<CutState>().finish(status);
    changed(app);
    if open {
        open_window(app);
    }
}

/// Obnoví položku menu podle stavu krájení a oznámí změnu oknu.
fn changed(app: &AppHandle) {
    if let Some(tray) = app.try_state::<TrayMenu>() {
        tray.show_cut(&app.state::<CutState>().get());
    }
    if let Err(e) = app.emit(CHANGED_EVENT, ()) {
        eprintln!("oznámení změny krájení selhalo: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use awp_core::cut::LowResolutionNamed;
    use awp_core::setup::SetupMember;

    fn done(current: bool, warnings: &[&str], problem: Option<&str>) -> CutStatus {
        CutStatus::Done {
            setup: "DELL".to_string(),
            current,
            warnings: warnings.iter().map(|w| w.to_string()).collect(),
            problem: problem.map(str::to_string),
        }
    }

    fn id(ordinal: u32) -> SetupId {
        SetupId(vec![SetupMember {
            identities: Vec::new(),
            ordinal,
        }])
    }

    fn cut_result(low: &[(&str, f64)]) -> CutResult {
        CutResult {
            setup_id: id(1),
            run: 7,
            low_resolution: low
                .iter()
                .map(|(name, magnification)| LowResolutionNamed {
                    member: SetupMember {
                        identities: Vec::new(),
                        ordinal: 0,
                    },
                    name: name.to_string(),
                    magnification: *magnification,
                })
                .collect(),
        }
    }

    fn setup_view(problem: Option<&str>) -> Result<SetupView, String> {
        Ok(SetupView {
            name: "DELL".to_string(),
            displays: Vec::new(),
            known: true,
            problem: problem.map(str::to_string),
        })
    }

    #[test]
    fn done_for_current_setup_with_warnings() {
        let status = done_status(
            "DELL".to_string(),
            &cut_result(&[("DELL P2419H", 1.44)]),
            Some(&id(1)),
            &setup_view(None),
        );
        assert_eq!(
            status,
            done(
                true,
                &["Obrázek je pro displej DELL P2419H malý, zvětší se 1,4×."],
                None
            )
        );
    }

    #[test]
    fn done_carries_problem_of_current_setup() {
        let status = done_status(
            "DELL".to_string(),
            &cut_result(&[]),
            Some(&id(1)),
            &setup_view(Some("pozadí")),
        );
        assert_eq!(status, done(true, &[], Some("pozadí")));
    }

    #[test]
    fn done_for_other_setup_is_not_current() {
        let status = done_status(
            "DELL".to_string(),
            &cut_result(&[]),
            Some(&id(2)),
            &setup_view(None),
        );
        assert_eq!(status, done(false, &[], None));
    }

    #[test]
    fn done_when_displays_unreadable_reports_problem() {
        let status = done_status(
            "DELL".to_string(),
            &cut_result(&[]),
            None,
            &Err("čtení selhalo".to_string()),
        );
        assert_eq!(status, done(true, &[], Some("čtení selhalo")));
    }

    #[test]
    fn warning_text_uses_decimal_comma() {
        assert_eq!(
            warning_text("DELL P2419H", 1.44),
            "Obrázek je pro displej DELL P2419H malý, zvětší se 1,4×."
        );
    }

    #[test]
    fn menu_while_busy() {
        assert_eq!(menu_item(&CutStatus::Busy), ("Krájím…", false));
    }

    #[test]
    fn menu_when_idle_or_done() {
        for status in [
            CutStatus::Idle,
            done(true, &[], None),
            CutStatus::Failed("chyba".to_string()),
        ] {
            assert_eq!(menu_item(&status), ("Vybrat obrázek…", true));
        }
    }

    #[test]
    fn opens_window_on_failure() {
        assert!(opens_window(&CutStatus::Failed("chyba".to_string())));
    }

    #[test]
    fn opens_window_on_warning() {
        assert!(opens_window(&done(true, &["malý"], None)));
    }

    #[test]
    fn opens_window_on_problem() {
        assert!(opens_window(&done(true, &[], Some("pozadí"))));
    }

    #[test]
    fn no_window_on_clean_success() {
        assert!(!opens_window(&done(true, &[], None)));
        assert!(!opens_window(&CutStatus::Idle));
        assert!(!opens_window(&CutStatus::Busy));
    }

    #[test]
    fn no_window_for_other_setup() {
        assert!(!opens_window(&done(false, &["malý"], Some("pozadí"))));
    }

    #[test]
    fn pick_is_ignored_while_busy() {
        let state = CutState::default();
        assert!(state.try_begin());
        assert!(!state.try_begin());
        assert_eq!(state.get(), CutStatus::Busy);
    }

    fn failed() -> CutStatus {
        CutStatus::Failed("chyba".to_string())
    }

    #[test]
    fn cancel_restores_previous_status() {
        let state = CutState::default();
        assert!(state.try_begin());
        state.finish(failed());
        assert!(state.try_begin());
        state.cancel();
        assert_eq!(state.get(), failed());
    }

    #[test]
    fn cancel_outside_busy_changes_nothing() {
        let state = CutState::default();
        assert!(state.try_begin());
        state.finish(done(true, &[], None));
        state.cancel();
        assert_eq!(state.get(), done(true, &[], None));
    }

    #[test]
    fn cancel_after_finish_does_not_restore_previous() {
        let state = CutState::default();
        assert!(state.try_begin());
        state.finish(failed());
        assert!(state.try_begin());
        state.finish(done(true, &[], None));
        state.cancel();
        assert_eq!(state.get(), done(true, &[], None));
    }

    #[test]
    fn repeated_cancel_keeps_status_from_first() {
        let state = CutState::default();
        assert!(state.try_begin());
        state.finish(failed());
        assert!(state.try_begin());
        state.cancel();
        assert_eq!(state.get(), failed());
        state.cancel();
        assert_eq!(state.get(), failed());
    }

    #[test]
    fn cancel_from_idle_returns_to_idle() {
        let state = CutState::default();
        assert!(state.try_begin());
        state.cancel();
        assert_eq!(state.get(), CutStatus::Idle);
    }

    #[test]
    fn begin_succeeds_again_after_finish_and_cancel() {
        let state = CutState::default();
        assert!(state.try_begin());
        state.finish(failed());
        assert!(state.try_begin());
        state.cancel();
        assert!(state.try_begin());
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "finish")]
    fn finish_without_begin_panics_in_debug() {
        CutState::default().finish(failed());
    }
}
