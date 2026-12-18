//! Ikona v liště s menu: název sestavy (neaktivní), Vybrat obrázek…, Otevřít AWP Trimmer,
//! Spouštět po přihlášení (zaškrtávací), O aplikaci AWP Trimmer, Nahlásit chybu nebo nápad…,
//! Ukončit.

use std::sync::atomic::{AtomicBool, Ordering};

use awp_core::view::{CutStatus, SetupView};
use tauri::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tauri::tray::{TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Manager, Wry, include_image};

use awp_macos::{
    LoginItem, MainThreadMarker, open_login_items_settings, set_login_item, show_about_panel,
};

use super::current::menu_label;
use super::cut::{menu_item, pick_and_cut};
use super::login::{LoginClick, login_click, login_menu, read_login};
use super::watch::refresh;

/// Id položky „Vybrat obrázek…“.
const CUT_ID: &str = "vybrat";
/// Id položky „Spouštět po přihlášení“.
const LOGIN_ID: &str = "po-prihlaseni";
/// Id položky „O aplikaci AWP Trimmer“.
const ABOUT_ID: &str = "o-aplikaci";
/// Id položky „Nahlásit chybu nebo nápad…“.
const REPORT_ID: &str = "nahlasit";
/// Výběr formuláře pro hlášení chyby nebo nápadu (GitHub Issues projektu).
const REPORT_URL: &str = "https://github.com/malcoolm/awp-trimmer/issues/new/choose";
/// Jméno aplikace v okně „O aplikaci“.
const APP_NAME: &str = "AWP Trimmer";
/// Autor v okně „O aplikaci“.
const COPYRIGHT: &str = "© 2026 Miroslav Beneš";

/// Otevře okno „O aplikaci“ se jménem, verzí a autorem. Události menu chodí v hlavním
/// vlákně.
fn show_about() {
    match MainThreadMarker::new() {
        Some(mtm) => show_about_panel(mtm, APP_NAME, env!("CARGO_PKG_VERSION"), COPYRIGHT),
        None => eprintln!("událost menu nepřišla v hlavním vlákně, okno „O aplikaci“ se neotevře"),
    }
}

/// Otevře hlášení chyby nebo nápadu ve výchozím prohlížeči. Na `open` se čeká ve vedlejším
/// vlákně, aby nezůstal neuklizený proces a hlavní vlákno nečekalo.
fn open_report() {
    std::thread::spawn(
        || match std::process::Command::new("open").arg(REPORT_URL).status() {
            Ok(status) if status.success() => {}
            Ok(status) => eprintln!("odkaz na hlášení nejde otevřít: open skončil s {status}"),
            Err(e) => eprintln!("odkaz na hlášení nejde otevřít: {e}"),
        },
    );
}

/// Menu v liště; ve stavu Tauri, aby šlo po změně sestavy přepsat.
pub struct TrayMenu {
    setup: MenuItem<Wry>,
    cut: MenuItem<Wry>,
    login: CheckMenuItem<Wry>,
    /// Poslední změna spouštění po přihlášení z menu selhala.
    login_failed: AtomicBool,
}

impl TrayMenu {
    /// Ukáže sestavu: přepíše její název. Chyby vypíše na stderr.
    pub fn show(&self, current: &Result<SetupView, String>) {
        if let Err(e) = self.setup.set_text(menu_label(current)) {
            eprintln!("přepsání názvu sestavy v menu selhalo: {e}");
        }
    }

    /// Ukáže stav krájení: text a aktivitu položky „Vybrat obrázek…“. Chyby vypíše na stderr.
    pub fn show_cut(&self, status: &CutStatus) {
        let (text, enabled) = menu_item(status);
        for result in [self.cut.set_text(text), self.cut.set_enabled(enabled)] {
            if let Err(e) = result {
                eprintln!("úprava položky „Vybrat obrázek…“ selhala: {e}");
            }
        }
    }

    /// Nastaví položku „Spouštět po přihlášení“ podle skutečného stavu v systému.
    pub fn show_login(&self) {
        let (availability, status) = read_login();
        let look = login_menu(
            availability,
            status,
            self.login_failed.load(Ordering::Relaxed),
        );
        for result in [
            self.login.set_text(look.text),
            self.login.set_enabled(look.enabled),
            self.login.set_checked(look.checked),
        ] {
            if let Err(e) = result {
                eprintln!("úprava položky „Spouštět po přihlášení“ selhala: {e}");
            }
        }
    }
}

/// Vytvoří ikonu v liště a ukáže v menu sestavu `current`.
pub fn create_tray(app: &App, current: &Result<SetupView, String>) -> tauri::Result<TrayMenu> {
    let setup = MenuItem::with_id(app, "sestava", menu_label(current), false, None::<&str>)?;
    let (cut_text, cut_enabled) = menu_item(&CutStatus::Idle);
    let cut = MenuItem::with_id(app, CUT_ID, cut_text, cut_enabled, None::<&str>)?;
    let open = MenuItem::with_id(app, "otevrit", "Otevřít AWP Trimmer", true, None::<&str>)?;
    let login = CheckMenuItem::with_id(
        app,
        LOGIN_ID,
        "Spouštět po přihlášení",
        true,
        false,
        None::<&str>,
    )?;
    let about = MenuItem::with_id(app, ABOUT_ID, "O aplikaci AWP Trimmer", true, None::<&str>)?;
    let report = MenuItem::with_id(
        app,
        REPORT_ID,
        "Nahlásit chybu nebo nápad…",
        true,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, "ukoncit", "Ukončit", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &setup,
            &cut,
            &PredefinedMenuItem::separator(app)?,
            &open,
            &login,
            &PredefinedMenuItem::separator(app)?,
            &about,
            &report,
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
        .on_tray_icon_event(on_tray_icon_event)
        .build(app)?;
    let tray = TrayMenu {
        setup,
        cut,
        login,
        login_failed: AtomicBool::new(false),
    };
    tray.show(current);
    tray.show_login();
    Ok(tray)
}

fn on_menu_event(app: &AppHandle, event: MenuEvent) {
    match event.id().as_ref() {
        "otevrit" => {
            // Na pokyn uživatele (ne pravidelným dotazováním) se sestava přečte znovu, aby
            // menu i okno nebyly zastaralé třeba po `awp-probe slice` za běhu aplikace.
            // Události menu chodí v hlavním vlákně.
            match MainThreadMarker::new() {
                Some(mtm) => {
                    refresh(app, mtm);
                }
                None => eprintln!("událost menu nepřišla v hlavním vlákně, sestava se neobnoví"),
            }
            open_window(app);
        }
        CUT_ID => pick_and_cut(app, true),
        LOGIN_ID => toggle_login(app),
        ABOUT_ID => show_about(),
        REPORT_ID => open_report(),
        "ukoncit" => app.exit(0),
        _ => {}
    }
}

/// Před otevřením menu (najetí na ikonu, kliknutí) obnoví „Spouštět po přihlášení“, aby
/// ukazovalo i změnu z Nastavení systému. Při otevření lišty z klávesnice (Ctrl+F8,
/// VoiceOver) žádná z těchto událostí nepřijde a položka může ukazovat stav z posledního
/// najetí myší; Tauri událost „menu se otevírá“ nenabízí.
fn on_tray_icon_event(tray: &TrayIcon, event: TrayIconEvent) {
    if matches!(
        event,
        TrayIconEvent::Enter { .. } | TrayIconEvent::Click { .. }
    ) {
        show_login(tray.app_handle());
    }
}

/// Provede akci podle stavu položky; zaškrtnutí pak vždy srovná podle systému (Tauri ho
/// po kliknutí přepne samo, i když změna selhala).
fn toggle_login(app: &AppHandle) {
    let (availability, status) = read_login();
    let result = match login_click(availability, status) {
        LoginClick::Register => set_login_item(true).map(|after| {
            if after == LoginItem::NeedsApproval {
                open_login_items_settings();
            }
        }),
        LoginClick::Unregister => set_login_item(false).map(|_| ()),
        LoginClick::OpenSettings => {
            open_login_items_settings();
            Ok(())
        }
        LoginClick::Nothing => Ok(()),
    };
    if let Err(e) = &result {
        eprintln!("spouštění po přihlášení nejde změnit: {e}");
    }
    if let Some(tray) = app.try_state::<TrayMenu>() {
        tray.login_failed.store(result.is_err(), Ordering::Relaxed);
        tray.show_login();
    }
}

fn show_login(app: &AppHandle) {
    if let Some(tray) = app.try_state::<TrayMenu>() {
        tray.show_login();
    }
}

/// Zobrazí hlavní okno a přenese ho do popředí.
pub(super) fn open_window(app: &AppHandle) {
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
