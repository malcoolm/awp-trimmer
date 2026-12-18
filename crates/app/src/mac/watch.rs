//! Hlídání změn sestavy: po ustálení přečte sestavu znovu, nastaví její řezy a obnoví menu
//! i okno. Po přepnutí plochy jen znovu nastaví řezy aktuální sestavy.

use std::cell::RefCell;
use std::sync::{Arc, PoisonError};
use std::time::Duration;

use awp_macos::{MainThreadMarker, SystemEvent, Watcher, watch};
use tauri::{AppHandle, Emitter, Manager};

use super::AppStore;
use super::current::CurrentSetup;
use super::cut::{recut_if_needed, while_recutting};
use super::settle::Settle;
use super::space::SpaceLog;
use super::sync::{reapply, sync};
use super::tray::TrayMenu;
use super::tuning::cancel_if_stale;

/// Jak dlouho musí být po poslední události klid, než se sestava přečte znovu.
pub const SETTLE_DELAY: Duration = Duration::from_secs(2);

/// O kolik se odloží nastavení řezů po přepnutí plochy. Při otevření víka a připojení
/// monitoru přijde `SpaceChanged` 7–9 ms před dávkou `DisplaysChanged` (macos-overeni body 7
/// a 9); po odložení už běží ustálení sestavy a přepnutí plochy se nechá na něm. Rychlá
/// přepnutí za sebou se slijí do jednoho nastavení.
pub const SPACE_DELAY: Duration = Duration::from_millis(200);

thread_local! {
    /// Registrace hlídání. `Watcher` není `Send` (drží `Rc`), proto žije v hlavním vlákně,
    /// a musí žít po celou dobu běhu aplikace: jeho zrušením by hlídání skončilo.
    static WATCHER: RefCell<Option<Watcher>> = const { RefCell::new(None) };
    /// Paměť poslední chyby při přepnutí plochy; používá se jen v hlavním vlákně.
    static SPACE_LOG: RefCell<SpaceLog> = RefCell::default();
}

/// Začne hlídat změny displejů, probuzení a přepnutí plochy. Po ustálení změny displejů
/// zavolá v hlavním vlákně `refresh`; po přepnutí plochy (s odložením `SPACE_DELAY`, mimo
/// ustálení) v hlavním vlákně znovu nastaví řezy aktuální sestavy.
pub fn start(app: &AppHandle, mtm: MainThreadMarker) {
    let app = app.clone();
    let settle = Arc::new(Settle::new(SETTLE_DELAY));
    let space_settle = Settle::new(SPACE_DELAY);
    let watcher = watch(mtm, move |event| match event {
        SystemEvent::DisplaysChanged | SystemEvent::Woke => {
            let app = app.clone();
            settle.trigger(move || {
                let handle = app.clone();
                let result = app.run_on_main_thread(move || {
                    let mtm =
                        MainThreadMarker::new().expect("run_on_main_thread běží v hlavním vlákně");
                    refresh(&handle, mtm);
                });
                if let Err(e) = result {
                    eprintln!("obnovení sestavy nejde naplánovat: {e}");
                }
            });
        }
        // Přepnutí plochy sestavu nemění: nastaví se jen řezy, menu a okno se nemění.
        // Rozhoduje se až po odložení, protože při otevření víka a připojení monitoru přijde
        // `SpaceChanged` dřív než `DisplaysChanged` (macos-overeni body 7, 9). Když pak běží
        // ustálení sestavy, nastavení řeší `refresh`.
        SystemEvent::SpaceChanged => {
            let app = app.clone();
            let settle = Arc::clone(&settle);
            space_settle.trigger(move || {
                let handle = app.clone();
                let result = app.run_on_main_thread(move || {
                    if settle.is_pending() {
                        return;
                    }
                    let mtm =
                        MainThreadMarker::new().expect("run_on_main_thread běží v hlavním vlákně");
                    let failure = reapply(mtm, handle.state::<AppStore>().0.as_ref());
                    let line = SPACE_LOG.with(|log| log.borrow_mut().report(failure));
                    if let Some(line) = line {
                        eprintln!("{line}");
                    }
                });
                if let Err(e) = result {
                    eprintln!("nastavení po přepnutí plochy nejde naplánovat: {e}");
                }
            });
        }
    });
    WATCHER.with(|cell| *cell.borrow_mut() = Some(watcher));
}

/// Založí novou paměť chyb přepnutí plochy a zapíše do ní řádek chyby, který právě vypsal
/// `sync`, aby se stejná chyba po přepnutí plochy nevypsala znovu. Volá se v hlavním vlákně.
pub(super) fn seed_space_log(failure: Option<String>) {
    SPACE_LOG.with(|log| {
        let mut fresh = SpaceLog::default();
        // Řádek už `sync` vypsal; vrácený řádek se proto zahodí.
        let _ = fresh.report(failure);
        *log.borrow_mut() = fresh;
    });
}

/// Přečte sestavu, nastaví její uložené řezy, uloží ji do stavu, obnoví menu a oznámí změnu
/// oknu. Když se od krájení změnilo sousedství nebo rozlišení, sestavu znovu nakrájí.
pub(super) fn refresh(app: &AppHandle, mtm: MainThreadMarker) {
    let synced = sync(mtm, app.state::<AppStore>().0.as_ref());
    seed_space_log(synced.failure);
    // Doladění změněné nebo nečitelné sestavy nemá smysl: okna by ležela jinde než displeje.
    cancel_if_stale(app, synced.setup.as_ref());
    // Po krájení volá `refresh` i `complete`, ještě ve stavu `Busy`; znovunakrájení se tak
    // nespustí samo znovu, jen se odloží (`recut_if_needed`). `complete` běží přes
    // `run_on_main_thread`, tedy až po návratu odsud.
    let recutting = synced
        .setup
        .as_ref()
        .is_some_and(|setup| recut_if_needed(app, setup));
    let current = while_recutting(synced.view, recutting);
    app.state::<TrayMenu>().show(&current);
    *app.state::<CurrentSetup>()
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = current;
    if let Err(e) = app.emit("sestava-zmenena", ()) {
        eprintln!("oznámení změny sestavy selhalo: {e}");
    }
}
