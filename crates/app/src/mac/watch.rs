//! Hlídání změn sestavy: po ustálení přečte sestavu znovu, nastaví její řezy a obnoví menu
//! i okno.

use std::cell::RefCell;
use std::sync::PoisonError;
use std::time::Duration;

use awp_macos::{MainThreadMarker, SystemEvent, Watcher, watch};
use tauri::{AppHandle, Emitter, Manager};

use super::AppStore;
use super::current::CurrentSetup;
use super::settle::Settle;
use super::sync::sync;
use super::tray::TrayMenu;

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

/// Přečte sestavu, nastaví její uložené řezy, uloží ji do stavu, obnoví menu a oznámí změnu
/// oknu.
pub(super) fn refresh(app: &AppHandle, mtm: MainThreadMarker) {
    let current = sync(mtm, app.state::<AppStore>().0.as_ref());
    app.state::<TrayMenu>().show(&current);
    *app.state::<CurrentSetup>()
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = current;
    if let Err(e) = app.emit("sestava-zmenena", ()) {
        eprintln!("oznámení změny sestavy selhalo: {e}");
    }
}
