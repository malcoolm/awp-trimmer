//! Aplikace v liště (Tauri): stav aktuální sestavy, ikona s menu, okno a hlídání změn.

pub mod current;
pub mod settle;
pub mod tray;
pub mod watch;

use std::sync::Mutex;

use awp_macos::MainThreadMarker;
use tauri::{ActivationPolicy, Manager, WindowEvent};

use current::{CurrentSetup, menu_label, read_current};
use tray::create_tray;

/// Spustí aplikaci: bez ikony v Docku, s ikonou v liště; zavření okna ho jen skryje.
pub fn run() {
    let result = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![current::aktualni_sestava])
        .setup(|app| {
            app.set_activation_policy(ActivationPolicy::Accessory);
            let mtm = MainThreadMarker::new().expect("setup běží v hlavním vlákně");
            let current = read_current(mtm);
            let item = create_tray(app, &menu_label(&current))?;
            app.manage(CurrentSetup(Mutex::new(current)));
            app.manage(item);
            watch::start(app.handle(), mtm);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if let Err(e) = window.hide() {
                    eprintln!("skrytí okna selhalo: {e}");
                }
            }
        })
        .run(tauri::generate_context!());
    if let Err(e) = result {
        eprintln!("AWP Trimmer selhal: {e}");
        std::process::exit(1);
    }
}
