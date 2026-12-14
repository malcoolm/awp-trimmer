//! Aktuální sestava: uložený stav a jeho popisek v menu.

use std::sync::{Mutex, PoisonError};

use awp_core::view::SetupView;
use tauri::State;

/// Poslední přečtená sestava (nebo text chyby), sdílená mezi menu a příkazem pro UI.
pub struct CurrentSetup(pub Mutex<Result<SetupView, String>>);

/// Text neaktivní položky menu: název sestavy (s upozorněním, když pozadí nejde nastavit), nebo „Sestavu nejde zjistit“.
pub fn menu_label(current: &Result<SetupView, String>) -> String {
    match current {
        Ok(view) if view.problem.is_some() => format!("{} – pozadí nejde nastavit", view.name),
        Ok(view) => view.name.clone(),
        Err(_) => "Sestavu nejde zjistit".to_string(),
    }
}

/// Zda menu nabídne „Nová sestava – nastavit“: jen u přečtené sestavy bez uložených řezů.
pub fn offer_new_setup(current: &Result<SetupView, String>) -> bool {
    matches!(current, Ok(view) if !view.known)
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
            known: false,
            problem: None,
        }
    }

    #[test]
    fn offer_new_setup_only_for_unknown() {
        assert!(offer_new_setup(&Ok(view("A"))));
        let known = SetupView {
            known: true,
            ..view("A")
        };
        assert!(!offer_new_setup(&Ok(known)));
        assert!(!offer_new_setup(&Err("selhalo".to_string())));
    }

    #[test]
    fn menu_label_for_setup() {
        let name = "2× DELL P2419H + Vestavěný displej";
        assert_eq!(menu_label(&Ok(view(name))), name);
    }

    #[test]
    fn menu_label_with_problem() {
        let broken = SetupView {
            problem: Some("rozlišení nesedí".to_string()),
            ..view("A")
        };
        assert_eq!(menu_label(&Ok(broken)), "A – pozadí nejde nastavit");
    }

    #[test]
    fn menu_label_for_error() {
        assert_eq!(
            menu_label(&Err("selhalo".to_string())),
            "Sestavu nejde zjistit"
        );
    }
}
