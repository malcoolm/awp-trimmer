//! Ikona v liště s menu: název sestavy (neaktivní), u neznámé sestavy „Nová sestava –
//! nastavit“, Otevřít AWP Trimmer, Ukončit.

use awp_core::view::SetupView;
use tauri::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{App, AppHandle, Manager, Wry, include_image};

use awp_macos::MainThreadMarker;

use super::current::{menu_label, offer_new_setup};
use super::watch::refresh;

/// Id položky „Nová sestava – nastavit“.
const NEW_SETUP_ID: &str = "nastavit";
/// Pozice položky „Nová sestava – nastavit“: hned pod názvem sestavy.
const NEW_SETUP_POSITION: usize = 1;

/// Menu v liště; ve stavu Tauri, aby šlo po změně sestavy přepsat.
pub struct TrayMenu {
    menu: Menu<Wry>,
    setup: MenuItem<Wry>,
    new_setup: MenuItem<Wry>,
}

impl TrayMenu {
    /// Ukáže sestavu: přepíše její název a podle toho, zda je neznámá, vloží nebo odebere
    /// položku „Nová sestava – nastavit“. Chyby vypíše na stderr.
    pub fn show(&self, current: &Result<SetupView, String>) {
        if let Err(e) = self.setup.set_text(menu_label(current)) {
            eprintln!("přepsání názvu sestavy v menu selhalo: {e}");
        }
        let offer = offer_new_setup(current);
        let shown = self.menu.get(NEW_SETUP_ID).is_some();
        let result = match (offer, shown) {
            (true, false) => self.menu.insert(&self.new_setup, NEW_SETUP_POSITION),
            (false, true) => self.menu.remove(&self.new_setup),
            _ => Ok(()),
        };
        if let Err(e) = result {
            eprintln!("úprava položky „Nová sestava – nastavit“ selhala: {e}");
        }
    }
}

/// Vytvoří ikonu v liště a ukáže v menu sestavu `current`.
pub fn create_tray(app: &App, current: &Result<SetupView, String>) -> tauri::Result<TrayMenu> {
    let setup = MenuItem::with_id(app, "sestava", menu_label(current), false, None::<&str>)?;
    let new_setup = MenuItem::with_id(
        app,
        NEW_SETUP_ID,
        "Nová sestava – nastavit",
        true,
        None::<&str>,
    )?;
    let open = MenuItem::with_id(app, "otevrit", "Otevřít AWP Trimmer", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "ukoncit", "Ukončit", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &setup,
            &PredefinedMenuItem::separator(app)?,
            &open,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    TrayIconBuilder::with_id("main")
        // Šablona: macOS ikonu přebarví podle světlé/tmavé lišty.
        .icon_templated(include_image!("icons/tray.png"))
        .show_menu_on_left_click(true)
        .menu(&menu)
        .on_menu_event(on_menu_event)
        .build(app)?;
    let tray = TrayMenu {
        menu,
        setup,
        new_setup,
    };
    tray.show(current);
    Ok(tray)
}

fn on_menu_event(app: &AppHandle, event: MenuEvent) {
    match event.id().as_ref() {
        "otevrit" | NEW_SETUP_ID => {
            // Na pokyn uživatele (ne pravidelným dotazováním) se sestava přečte znovu, aby
            // menu i okno nebyly zastaralé třeba po `awp-probe slice` za běhu aplikace.
            // Události menu chodí v hlavním vlákně.
            match MainThreadMarker::new() {
                Some(mtm) => refresh(app, mtm),
                None => eprintln!("událost menu nepřišla v hlavním vlákně, sestava se neobnoví"),
            }
            open_window(app);
        }
        "ukoncit" => app.exit(0),
        _ => {}
    }
}

/// Zobrazí hlavní okno a přenese ho do popředí.
fn open_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        eprintln!("okno main neexistuje");
        return;
    };
    for result in [window.show(), window.unminimize(), window.set_focus()] {
        if let Err(e) = result {
            eprintln!("otevření okna selhalo: {e}");
        }
    }
}
