//! Aktuální sestava: čtení z macOS, uložený stav a jeho popisek v menu.

use std::sync::{Mutex, PoisonError};

use awp_core::setup::Setup;
use awp_core::view::{SetupView, setup_view};
use awp_macos::MainThreadMarker;
use tauri::State;

/// Poslední přečtená sestava (nebo text chyby), sdílená mezi menu a příkazem pro UI.
pub struct CurrentSetup(pub Mutex<Result<SetupView, String>>);

/// Přečte displeje a sestaví pohled na sestavu. Chybu vypíše na stderr a vrátí jako text.
pub fn read_current(mtm: MainThreadMarker) -> Result<SetupView, String> {
    awp_macos::displays(mtm)
        .map(|displays| setup_view(&Setup::from_displays(&displays)))
        .map_err(|e| {
            let text = e.to_string();
            eprintln!("čtení displejů selhalo: {text}");
            text
        })
}

/// Text neaktivní položky menu: název sestavy, nebo „Sestavu nejde zjistit“.
pub fn menu_label(current: &Result<SetupView, String>) -> String {
    match current {
        Ok(view) => view.name.clone(),
        Err(_) => "Sestavu nejde zjistit".to_string(),
    }
}

/// Příkaz pro UI: vrátí uloženou sestavu. Jen čte stav, AppKit nevolá.
#[tauri::command]
pub fn aktualni_sestava(state: State<CurrentSetup>) -> Result<SetupView, String> {
    state
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(name: &str) -> SetupView {
        SetupView {
            name: name.to_string(),
            displays: Vec::new(),
        }
    }

    #[test]
    fn menu_label_for_setup() {
        let name = "2× DELL P2419H + Vestavěný displej";
        assert_eq!(menu_label(&Ok(view(name))), name);
    }

    #[test]
    fn menu_label_for_error() {
        assert_eq!(
            menu_label(&Err("selhalo".to_string())),
            "Sestavu nejde zjistit"
        );
    }
}
