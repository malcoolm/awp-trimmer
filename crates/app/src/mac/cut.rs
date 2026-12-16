//! Krájení obrázku z menu: stav, podoba položky menu a rozhodnutí o otevření okna.

// Dočasně, než se funkce zapojí (zapojí Task 5).
#![cfg_attr(not(test), allow(dead_code))]

use std::sync::{Mutex, PoisonError};

use awp_core::view::CutStatus;

/// Text položky, když se dá vybrat obrázek.
const PICK_LABEL: &str = "Vybrat obrázek…";
/// Text položky během panelu a krájení.
const BUSY_LABEL: &str = "Krájím…";

/// Upozornění na nízké rozlišení: obrázek se pro displej zvětší `magnification`×.
pub fn warning_text(name: &str, magnification: f64) -> String {
    let factor = format!("{magnification:.1}").replace('.', ",");
    format!("Obrázek je pro displej {name} malý, zvětší se {factor}×.")
}

/// Text a aktivita položky menu podle stavu: během panelu a krájení neaktivní.
pub fn menu_item(status: &CutStatus) -> (&'static str, bool) {
    match status {
        CutStatus::Busy => (BUSY_LABEL, false),
        _ => (PICK_LABEL, true),
    }
}

/// Zda se má po krájení z menu otevřít okno: při selhání, nebo když se krájelo pro právě
/// připojenou sestavu a je co hlásit (upozornění či problém s pozadím).
pub fn opens_window(status: &CutStatus) -> bool {
    match status {
        CutStatus::Failed(_) => true,
        CutStatus::Done {
            current,
            warnings,
            problem,
            ..
        } => *current && (problem.is_some() || !warnings.is_empty()),
        _ => false,
    }
}

/// Aktuální a předchozí stav pod jedním zámkem, aby byly změny atomické.
struct Inner {
    status: CutStatus,
    previous: CutStatus,
}

/// Stav krájení sdílený mezi hlavním vláknem a vláknem krájení.
pub struct CutState(Mutex<Inner>);

impl Default for CutState {
    fn default() -> Self {
        Self(Mutex::new(Inner {
            status: CutStatus::Idle,
            previous: CutStatus::Idle,
        }))
    }
}

impl CutState {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Přejde na `Busy` a uloží předchozí stav; `false`, když už `Busy` je.
    pub fn try_begin(&self) -> bool {
        let mut inner = self.lock();
        if inner.status == CutStatus::Busy {
            return false;
        }
        inner.previous = std::mem::replace(&mut inner.status, CutStatus::Busy);
        true
    }

    /// Zrušený výběr: vrátí stav před `try_begin`.
    pub fn cancel(&self) {
        let mut inner = self.lock();
        inner.status = inner.previous.clone();
    }

    /// Krájení skončilo: nastaví výsledný stav.
    pub fn finish(&self, status: CutStatus) {
        self.lock().status = status;
    }

    /// Kopie aktuálního stavu.
    pub fn get(&self) -> CutStatus {
        self.lock().status.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn done(current: bool, warnings: &[&str], problem: Option<&str>) -> CutStatus {
        CutStatus::Done {
            setup: "DELL".to_string(),
            current,
            warnings: warnings.iter().map(|w| w.to_string()).collect(),
            problem: problem.map(str::to_string),
        }
    }

    #[test]
    fn warning_text_uses_decimal_comma() {
        assert_eq!(
            warning_text("DELL P2419H", 1.44),
            "Obrázek je pro displej DELL P2419H malý, zvětší se 1,4×."
        );
    }

    #[test]
    fn menu_while_busy() {
        assert_eq!(menu_item(&CutStatus::Busy), ("Krájím…", false));
    }

    #[test]
    fn menu_when_idle_or_done() {
        for status in [
            CutStatus::Idle,
            done(true, &[], None),
            CutStatus::Failed("chyba".to_string()),
        ] {
            assert_eq!(menu_item(&status), ("Vybrat obrázek…", true));
        }
    }

    #[test]
    fn opens_window_on_failure() {
        assert!(opens_window(&CutStatus::Failed("chyba".to_string())));
    }

    #[test]
    fn opens_window_on_warning() {
        assert!(opens_window(&done(true, &["malý"], None)));
    }

    #[test]
    fn opens_window_on_problem() {
        assert!(opens_window(&done(true, &[], Some("pozadí"))));
    }

    #[test]
    fn no_window_on_clean_success() {
        assert!(!opens_window(&done(true, &[], None)));
        assert!(!opens_window(&CutStatus::Idle));
        assert!(!opens_window(&CutStatus::Busy));
    }

    #[test]
    fn no_window_for_other_setup() {
        assert!(!opens_window(&done(false, &["malý"], Some("pozadí"))));
    }

    #[test]
    fn pick_is_ignored_while_busy() {
        let state = CutState::default();
        assert!(state.try_begin());
        assert!(!state.try_begin());
        assert_eq!(state.get(), CutStatus::Busy);
    }

    #[test]
    fn cancel_restores_previous_status() {
        let state = CutState::default();
        state.finish(CutStatus::Failed("chyba".to_string()));
        assert!(state.try_begin());
        state.cancel();
        assert_eq!(state.get(), CutStatus::Failed("chyba".to_string()));
    }
}
