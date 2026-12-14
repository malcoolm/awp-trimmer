//! Ikona v liště s menu: název sestavy (neaktivní), Otevřít AWP Trimmer, Ukončit.

use tauri::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{App, AppHandle, Manager, Wry, include_image};

/// Položka menu s názvem sestavy; ve stavu Tauri, aby šla po změně sestavy přepsat.
#[expect(
    dead_code,
    reason = "text přepisuje až sledování změn sestavy (#9); pak expect sám selže a půjde pryč"
)]
pub struct SetupMenuItem(pub MenuItem<Wry>);

/// Vytvoří ikonu v liště; `label` je text první (neaktivní) položky s názvem sestavy.
pub fn create_tray(app: &App, label: &str) -> tauri::Result<SetupMenuItem> {
    let setup = MenuItem::with_id(app, "sestava", label, false, None::<&str>)?;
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
    Ok(SetupMenuItem(setup))
}

fn on_menu_event(app: &AppHandle, event: MenuEvent) {
    match event.id().as_ref() {
        "otevrit" => open_window(app),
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
