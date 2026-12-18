//! Krájení obrázku z menu a z okna: výběr souboru, krájení ve vedlejším vlákně, stav, podoba
//! položky menu a rozhodnutí o otevření okna.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use awp_core::cut::{CutResult, DEFAULT_GAP_MM, RecutReason, cut_for_setup, recut, recut_reason};
use awp_core::layout::PhysicalLayout;
use awp_core::setup::Setup;
use awp_core::store::{Store, setup_key};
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
pub const NO_STORE: &str = "úložiště aplikace nejde najít";
/// Chyba, když se krájí jiný obrázek.
pub(super) const BUSY: &str = "krájení už běží";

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
/// připojenou sestavu `current` a je co hlásit (upozornění či problém s pozadím). Když
/// displeje nejde přečíst (`Err`), otevře se vždy (okno chybu ukáže).
pub fn opens_window(status: &CutStatus, current: &Result<SetupView, String>) -> bool {
    match status {
        CutStatus::Failed(_) => true,
        CutStatus::Done {
            setup_key,
            warnings,
            problem,
            ..
        } => match current {
            Ok(view) => view.key == *setup_key && (problem.is_some() || !warnings.is_empty()),
            Err(_) => true,
        },
        _ => false,
    }
}

/// Výsledný stav úspěšného krájení pro sestavu `setup` (název). `current` je pohled na právě
/// připojenou sestavu po `refresh`; její problém s pozadím se převezme, jen když je to sestava,
/// pro kterou se krájelo. Když displeje nejde přečíst (`Err`), text chyby je problém.
pub fn done_status(
    setup: String,
    result: &CutResult,
    current: &Result<SetupView, String>,
) -> CutStatus {
    let warnings = result
        .low_resolution
        .iter()
        .map(|low| warning_text(&low.name, low.magnification))
        .collect();
    let key = setup_key(&result.setup_id);
    let problem = match current {
        Ok(view) if view.key == key => view.problem.clone(),
        Ok(_) => None,
        Err(text) => Some(text.clone()),
    };
    CutStatus::Done {
        setup,
        setup_key: key,
        warnings,
        problem,
    }
}

/// Aktuální a předchozí stav pod jedním zámkem, aby byly změny atomické.
struct Inner {
    status: CutStatus,
    previous: CutStatus,
    /// Během krájení se přeskočilo znovunakrájení; po skončení se sestava zkontroluje znovu.
    recheck: bool,
}

/// Stav krájení sdílený mezi hlavním vláknem a vláknem krájení.
pub struct CutState(Mutex<Inner>);

impl Default for CutState {
    fn default() -> Self {
        Self(Mutex::new(Inner {
            status: CutStatus::Idle,
            previous: CutStatus::Idle,
            recheck: false,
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

    /// Zapamatuje si, že se během krájení přeskočilo znovunakrájení.
    pub fn defer_recheck(&self) {
        self.lock().recheck = true;
    }

    /// Zda se má po skončení krájení sestava zkontrolovat znovu; příznak tím smaže.
    pub fn take_recheck(&self) -> bool {
        std::mem::take(&mut self.lock().recheck)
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
                    recheck_if_deferred(&handle);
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
            Ok(displays) => {
                let job = move |store: &Store, setup: &Setup| {
                    cut_for_setup(store, setup, &path, DEFAULT_GAP_MM).map_err(|e| e.to_string())
                };
                let setup = Setup::from_displays(&displays);
                spawn_cut(&handle, setup, job, from_menu, CutStatus::Failed);
            }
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

/// Nakrájí obrázek sestavy podle rozmístění z okna a rozmístění uloží (ve vedlejším
/// vlákně). Během jiného krájení vrátí chybu a nic neudělá.
pub fn start_recut(app: &AppHandle, setup: Setup, layout: PhysicalLayout) -> Result<(), String> {
    if !app.state::<CutState>().try_begin() {
        return Err(BUSY.to_string());
    }
    changed(app);
    let job = move |store: &Store, setup: &Setup| {
        recut(store, setup, Some(layout), DEFAULT_GAP_MM).map_err(|e| e.to_string())
    };
    spawn_cut(app, setup, job, false, CutStatus::Failed);
    Ok(())
}

/// Řádek logu pro automatické znovunakrájení sestavy `setup_name`.
fn recut_line(setup_name: &str, reason: RecutReason) -> String {
    let what = match reason {
        RecutReason::Layout => "změnilo se sousedství displejů",
        RecutReason::Resolution => "změnilo se rozlišení",
    };
    format!("sestava {setup_name}: {what}, obrázek se znovu nakrájí")
}

/// Pohled na sestavu, kterou aplikace právě znovu krájí: problém starých řezů (nesedí
/// rozlišením) se nehlásí, krájení ho řeší; když selže, hlásí se jeho chyba.
pub fn while_recutting(
    view: Result<SetupView, String>,
    recutting: bool,
) -> Result<SetupView, String> {
    match view {
        Ok(mut view) if recutting => {
            view.problem = None;
            Ok(view)
        }
        other => other,
    }
}

/// Znovu nakrájí obrázek sestavy `setup` z kopie v knihovně, když se od krájení změnilo
/// sousedství, velikosti nebo rozlišení displejů (`recut_reason`). Krájí stejnou cestou jako
/// krájení z okna, okno se samo neotevře. Když krájení už běží, odloží to: po jeho skončení
/// se sestava zkontroluje znovu. Vrátí `true`, když se znovu krájí nebo je to odložené.
/// Volá se v hlavním vlákně (start, `refresh`).
pub fn recut_if_needed(app: &AppHandle, setup: &Setup) -> bool {
    let Some(store) = &app.state::<AppStore>().0 else {
        return false;
    };
    let reason = match recut_reason(store, setup) {
        Ok(Some(reason)) => reason,
        Ok(None) => return false,
        Err(e) => {
            eprintln!("nejde zjistit, zda sestavu znovu nakrájet: {e}");
            return false;
        }
    };
    if !app.state::<CutState>().try_begin() {
        eprintln!("krájení už běží, sestava se zkontroluje znovu po jeho skončení");
        app.state::<CutState>().defer_recheck();
        return true;
    }
    eprintln!("{}", recut_line(&setup_name(setup), reason));
    changed(app);
    let job = |store: &Store, setup: &Setup| {
        recut(store, setup, None, DEFAULT_GAP_MM).map_err(|e| e.to_string())
    };
    spawn_cut(app, setup.clone(), job, false, CutStatus::RecutFailed);
    true
}

/// Spustí krájení `job` ve vedlejším vlákně a výsledek předá do hlavního vlákna. `failed`
/// udělá z textu chyby výsledný stav (krájení z okna a menu, nebo automatické).
fn spawn_cut(
    app: &AppHandle,
    setup: Setup,
    job: impl FnOnce(&Store, &Setup) -> Result<CutResult, String> + Send + 'static,
    from_menu: bool,
    failed: fn(String) -> CutStatus,
) {
    let handle = app.clone();
    let spawned = std::thread::Builder::new()
        .name("krajeni".to_string())
        .spawn(move || {
            let result = match &handle.state::<AppStore>().0 {
                // Panika při krájení (třeba v dekodéru obrázku) nesmí nechat stav `Busy`.
                Some(store) => match catch_unwind(AssertUnwindSafe(|| job(store, &setup))) {
                    Ok(result) => result,
                    Err(_) => Err("krájení skončilo nečekanou chybou".to_string()),
                },
                None => Err(NO_STORE.to_string()),
            };
            let main = handle.clone();
            let scheduled = handle.run_on_main_thread(move || {
                let mtm =
                    MainThreadMarker::new().expect("run_on_main_thread běží v hlavním vlákně");
                complete(&main, mtm, &setup, result, from_menu, failed);
            });
            if let Err(e) = scheduled {
                let status = failed(format!("výsledek krájení nejde předat: {e}"));
                finish(&handle, status, from_menu);
            }
        });
    if let Err(e) = spawned {
        let status = failed(format!("krájení nejde spustit: {e}"));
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
    failed: fn(String) -> CutStatus,
) {
    let cut = match result {
        Ok(cut) => cut,
        Err(text) => return finish(app, failed(text), from_menu),
    };
    refresh(app, mtm);
    if let Some(store) = &app.state::<AppStore>().0 {
        store.prune(&cut.setup_id, cut.run);
    }
    let status = done_status(setup_name(setup), &cut, &current_setup(app));
    finish(app, status, from_menu);
}

/// Kopie pohledu na právě připojenou sestavu (jak ji naposledy přečetl `refresh`).
fn current_setup(app: &AppHandle) -> Result<SetupView, String> {
    app.state::<CurrentSetup>()
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Zapíše výsledek krájení, chybu vypíše na stderr, obnoví menu, oznámí změnu oknu a při
/// krájení z menu případně otevře okno.
fn finish(app: &AppHandle, status: CutStatus, from_menu: bool) {
    match &status {
        CutStatus::Failed(text) => eprintln!("krájení selhalo: {text}"),
        CutStatus::RecutFailed(text) => eprintln!("znovunakrájení selhalo: {text}"),
        _ => {}
    }
    let open = from_menu && opens_window(&status, &current_setup(app));
    app.state::<CutState>().finish(status);
    changed(app);
    recheck_if_deferred(app);
    if open {
        open_window(app);
    }
}

/// Když se během krájení přeskočilo znovunakrájení, přečte sestavu znovu v hlavním vlákně
/// (`refresh`: nastaví řezy a případně znovu nakrájí). Smyčka nevznikne: příznak nastaví jen
/// `recut_if_needed` během `Busy` a kontrola sama krájí jen mimo `Busy`.
fn recheck_if_deferred(app: &AppHandle) {
    if !app.state::<CutState>().take_recheck() {
        return;
    }
    let handle = app.clone();
    let result = app.run_on_main_thread(move || {
        let mtm = MainThreadMarker::new().expect("run_on_main_thread běží v hlavním vlákně");
        refresh(&handle, mtm);
    });
    if let Err(e) = result {
        eprintln!("nová kontrola sestavy po krájení nejde naplánovat: {e}");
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
    use awp_core::setup::{SetupId, SetupMember};
    use awp_core::store::setup_key;

    fn id(ordinal: u32) -> SetupId {
        SetupId(vec![SetupMember {
            identities: Vec::new(),
            ordinal,
        }])
    }

    /// Klíč sestavy, pro kterou se krájelo (`cut_result`).
    fn cut_key() -> String {
        setup_key(&id(1))
    }

    fn done(warnings: &[&str], problem: Option<&str>) -> CutStatus {
        CutStatus::Done {
            setup: "DELL".to_string(),
            setup_key: cut_key(),
            warnings: warnings.iter().map(|w| w.to_string()).collect(),
            problem: problem.map(str::to_string),
        }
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

    /// Připojená sestava `ordinal` (1 = ta, pro kterou se krájelo) s problémem `problem`.
    fn setup_view(ordinal: u32, problem: Option<&str>) -> Result<SetupView, String> {
        Ok(SetupView {
            name: "DELL".to_string(),
            key: setup_key(&id(ordinal)),
            displays: Vec::new(),
            known: true,
            problem: problem.map(str::to_string),
        })
    }

    #[test]
    fn recutting_hides_problem_of_old_slices() {
        let view = setup_view(1, Some("řez nesedí"));
        assert_eq!(while_recutting(view.clone(), true), setup_view(1, None));
        assert_eq!(while_recutting(view.clone(), false), view);
        let unreadable: Result<SetupView, String> = Err("displeje".to_string());
        assert_eq!(while_recutting(unreadable.clone(), true), unreadable);
    }

    #[test]
    fn recut_log_line_names_reason() {
        assert_eq!(
            recut_line("DELL", RecutReason::Layout),
            "sestava DELL: změnilo se sousedství displejů, obrázek se znovu nakrájí"
        );
        assert_eq!(
            recut_line("DELL", RecutReason::Resolution),
            "sestava DELL: změnilo se rozlišení, obrázek se znovu nakrájí"
        );
    }

    #[test]
    fn done_for_current_setup_with_warnings() {
        let status = done_status(
            "DELL".to_string(),
            &cut_result(&[("DELL P2419H", 1.44)]),
            &setup_view(1, None),
        );
        assert_eq!(
            status,
            done(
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
            &setup_view(1, Some("pozadí")),
        );
        assert_eq!(status, done(&[], Some("pozadí")));
    }

    #[test]
    fn done_for_other_setup_ignores_problem() {
        let status = done_status(
            "DELL".to_string(),
            &cut_result(&[]),
            &setup_view(2, Some("pozadí")),
        );
        assert_eq!(status, done(&[], None));
    }

    #[test]
    fn done_when_displays_unreadable_reports_problem() {
        let status = done_status(
            "DELL".to_string(),
            &cut_result(&[]),
            &Err("čtení selhalo".to_string()),
        );
        assert_eq!(status, done(&[], Some("čtení selhalo")));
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
            done(&[], None),
            CutStatus::Failed("chyba".to_string()),
        ] {
            assert_eq!(menu_item(&status), ("Vybrat obrázek…", true));
        }
    }

    #[test]
    fn opens_window_on_failure() {
        let failed = CutStatus::Failed("chyba".to_string());
        assert!(opens_window(&failed, &setup_view(1, None)));
        assert!(opens_window(&failed, &Err("čtení selhalo".to_string())));
    }

    #[test]
    fn opens_window_on_warning() {
        assert!(opens_window(&done(&["malý"], None), &setup_view(1, None)));
    }

    #[test]
    fn opens_window_on_problem() {
        assert!(opens_window(
            &done(&[], Some("pozadí")),
            &setup_view(1, Some("pozadí"))
        ));
    }

    #[test]
    fn opens_window_when_displays_unreadable() {
        assert!(opens_window(
            &done(&[], Some("čtení selhalo")),
            &Err("čtení selhalo".to_string())
        ));
    }

    #[test]
    fn no_window_on_clean_success() {
        let current = setup_view(1, None);
        assert!(!opens_window(&done(&[], None), &current));
        assert!(!opens_window(&CutStatus::Idle, &current));
        assert!(!opens_window(&CutStatus::Busy, &current));
    }

    #[test]
    fn no_window_for_other_setup() {
        assert!(!opens_window(
            &done(&["malý"], Some("pozadí")),
            &setup_view(2, None)
        ));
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
        state.finish(done(&[], None));
        state.cancel();
        assert_eq!(state.get(), done(&[], None));
    }

    #[test]
    fn cancel_after_finish_does_not_restore_previous() {
        let state = CutState::default();
        assert!(state.try_begin());
        state.finish(failed());
        assert!(state.try_begin());
        state.finish(done(&[], None));
        state.cancel();
        assert_eq!(state.get(), done(&[], None));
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
    fn deferred_recheck_is_taken_once() {
        let state = CutState::default();
        assert!(state.try_begin());
        state.defer_recheck();
        state.finish(done(&[], None));
        assert!(state.take_recheck());
        assert!(!state.take_recheck());
    }

    #[test]
    fn deferred_recheck_survives_cancel() {
        let state = CutState::default();
        assert!(state.try_begin());
        state.defer_recheck();
        state.cancel();
        assert!(state.take_recheck());
    }

    #[test]
    fn no_recheck_without_defer() {
        let state = CutState::default();
        assert!(state.try_begin());
        state.finish(failed());
        assert!(!state.take_recheck());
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
