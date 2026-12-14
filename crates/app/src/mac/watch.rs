//! Hlídání změn sestavy: po ustálení přečte sestavu znovu a obnoví menu i okno.

use std::cell::RefCell;
use std::sync::PoisonError;
use std::time::Duration;

use awp_macos::{MainThreadMarker, SystemEvent, Watcher, watch};
use tauri::{AppHandle, Emitter, Manager};

use super::current::{CurrentSetup, menu_label, read_current};
use super::settle::Settle;
use super::tray::SetupMenuItem;

/// Jak dlouho musí být po poslední události klid, než se sestava přečte znovu.
pub const SETTLE_DELAY: Duration = Duration::from_secs(2);

thread_local! {
    /// Registrace hlídání. `Watcher` není `Send` (drží `Rc`), proto žije v hlavním vlákně,
    /// a musí žít po celou dobu běhu aplikace: jeho zrušením by hlídání skončilo.
    static WATCHER: RefCell<Option<Watcher>> = const { RefCell::new(None) };
}

/// Začne hlídat změny displejů a probuzení; po ustálení zavolá v hlavním vlákně `refresh`.
pub fn start(app: &AppHandle, mtm: MainThreadMarker) {
    let app = app.clone();
    let settle = Settle::new(SETTLE_DELAY);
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
        // Přepnutí plochy sestavu nemění; reaguje se na něj až v #11.
        SystemEvent::SpaceChanged => {}
    });
    WATCHER.with(|cell| *cell.borrow_mut() = Some(watcher));
}

/// Přečte sestavu, uloží ji do stavu, přepíše položku v menu a oznámí změnu oknu.
fn refresh(app: &AppHandle, mtm: MainThreadMarker) {
    let current = read_current(mtm);
    let label = menu_label(&current);
    *app.state::<CurrentSetup>()
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = current;
    if let Err(e) = app.state::<SetupMenuItem>().0.set_text(label) {
        eprintln!("přepsání názvu sestavy v menu selhalo: {e}");
    }
    if let Err(e) = app.emit("sestava-zmenena", ()) {
        eprintln!("oznámení změny sestavy selhalo: {e}");
    }
}
