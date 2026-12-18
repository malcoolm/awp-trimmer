//! Aplikace v liště (Tauri): stav aktuální sestavy, ikona s menu, okno, hlídání změn
//! krájení obrázku a doladění rozmístění obrazcem.

pub mod arrange;
pub mod current;
pub mod cut;
pub mod login;
pub mod settle;
pub mod space;
pub mod sync;
pub mod tray;
pub mod tuning;
pub mod watch;

use std::sync::Mutex;

use awp_core::store::Store;
use awp_macos::MainThreadMarker;
use tauri::{ActivationPolicy, Manager, WindowEvent};

use current::CurrentSetup;
use cut::CutState;
use sync::sync;
use tray::create_tray;
use tuning::TuningState;

/// Úložiště aplikace; `None`, když jeho adresář nejde zjistit.
pub struct AppStore(pub Option<Store>);

/// Spustí aplikaci: bez ikony v Docku, s ikonou v liště; zavření okna ho jen skryje.
pub fn run() {
    let builder = tauri::Builder::default()
        .manage(CutState::default())
        .manage(TuningState::default())
        .invoke_handler(tauri::generate_handler![
            arrange::nahled_obrazku,
            arrange::pouzit_rozmisteni,
            arrange::rozmisteni_sestavy,
            arrange::ulozit_ramecek,
            current::aktualni_sestava,
            cut::vybrat_obrazek,
            cut::stav_krajeni,
            tuning::zahajit_doladeni,
            tuning::stav_doladeni,
            tuning::doladeni_vybrat,
            tuning::doladeni_posun,
            tuning::doladeni_potvrdit,
            tuning::doladeni_zrusit
        ])
        .setup(|app| {
            let mtm = MainThreadMarker::new().expect("setup běží v hlavním vlákně");
            // Hlídat se začíná před prvním čtením, aby se neztratila změna mezi nimi.
            // `refresh` i nastavení po přepnutí plochy běží jen přes `run_on_main_thread`,
            // tedy až po návratu ze `setup` (to běží v hlavním vlákně), kdy už jsou
            // `AppStore`, `CurrentSetup` i `TrayMenu` ve stavu.
            watch::start(app.handle(), mtm);
            let store = match awp_macos::app_support_dir() {
                Ok(dir) => Some(Store::new(dir)),
                Err(e) => {
                    eprintln!("úložiště aplikace nejde najít: {e}");
                    None
                }
            };
            // Pozadí známé sestavy se nastaví hned při startu, bez čekání na událost.
            let synced = sync(mtm, store.as_ref());
            // Chyba vypsaná při startu se po přepnutí plochy nevypíše znovu.
            watch::seed_space_log(synced.failure);
            app.manage(AppStore(store));
            // Displeje se mohly přerovnat nebo změnit rozlišení, když aplikace neběžela.
            // Krájení doběhne přes `run_on_main_thread`, tedy až po návratu ze `setup`, kdy
            // už je `CurrentSetup` i `TrayMenu` ve stavu.
            let recutting = synced
                .setup
                .as_ref()
                .is_some_and(|setup| cut::recut_if_needed(app.handle(), setup));
            let current = cut::while_recutting(synced.view, recutting);
            let tray = create_tray(app, &current)?;
            app.manage(CurrentSetup(Mutex::new(current)));
            // Menu vzniká s položkou „Vybrat obrázek…“; když se už při startu krájí, ukáže
            // „Krájím…“.
            tray.show_cut(&app.state::<CutState>().get());
            app.manage(tray);
            Ok(())
        })
        .on_window_event(|window, event| match event {
            // Zavření hlavního okna ho jen skryje; okna doladění se zavřou doopravdy.
            WindowEvent::CloseRequested { api, .. } if window.label() == tuning::MAIN_WINDOW => {
                api.prevent_close();
                if let Err(e) = window.hide() {
                    eprintln!("skrytí okna selhalo: {e}");
                }
            }
            // Zavřené okno doladění zruší celé doladění.
            WindowEvent::Destroyed => tuning::window_destroyed(window.app_handle(), window.label()),
            _ => {}
        });
    // Zásada „Accessory“ se musí nastavit před spuštěním smyčky: tao při startu nejdřív
    // použije výchozí „Regular“ (ikona v Docku, převzetí fokusu), a to před voláním `setup`.
    let result = builder.build(tauri::generate_context!()).map(|mut app| {
        app.set_activation_policy(ActivationPolicy::Accessory);
        app.run(|_, _| {});
    });
    if let Err(e) = result {
        eprintln!("AWP Trimmer selhal: {e}");
        std::process::exit(1);
    }
}
