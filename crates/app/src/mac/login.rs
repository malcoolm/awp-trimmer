//! Položka menu „Spouštět po přihlášení“: podoba podle stavu a akce po kliknutí.

use awp_macos::{LoginItem, LoginUnavailable, login_availability, login_item_status};

/// Text položky, když spouštění po přihlášení jde nastavit.
const LABEL: &str = "Spouštět po přihlášení";

/// Jak má položka menu vypadat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginMenu {
    pub text: &'static str,
    pub enabled: bool,
    pub checked: bool,
}

/// Co udělat po kliknutí na položku.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginClick {
    Register,
    Unregister,
    OpenSettings,
    Nothing,
}

/// Podoba položky: zaškrtnutá jen při skutečně zapnutém spouštění; nedostupná je neaktivní
/// s důvodem v textu.
pub fn login_menu(availability: Result<(), LoginUnavailable>, status: LoginItem) -> LoginMenu {
    let unavailable = |text| LoginMenu {
        text,
        enabled: false,
        checked: false,
    };
    match (availability, status) {
        (Err(LoginUnavailable::Translocated), _) => {
            unavailable("Spouštět po přihlášení (nejdřív přesuňte do Aplikací)")
        }
        (Err(LoginUnavailable::NotBundle), _) => {
            unavailable("Spouštět po přihlášení (jen v sestavené aplikaci)")
        }
        (Ok(()), LoginItem::NeedsApproval) => LoginMenu {
            text: "Spouštět po přihlášení – povolit v Nastavení",
            enabled: true,
            checked: false,
        },
        (Ok(()), status) => LoginMenu {
            text: LABEL,
            enabled: true,
            checked: status == LoginItem::On,
        },
    }
}

/// Přečte dostupnost (podle cesty k vlastní binárce; když ji nejde zjistit, bere se jako
/// `NotBundle`) a stav ze systému; u nedostupné se systém neptá a stav je `Off`.
pub fn read_login() -> (Result<(), LoginUnavailable>, LoginItem) {
    let availability = std::env::current_exe()
        .map_err(|_| LoginUnavailable::NotBundle)
        .and_then(|exe| login_availability(&exe));
    let status = match availability {
        Ok(()) => login_item_status(),
        Err(_) => LoginItem::Off,
    };
    (availability, status)
}

/// Akce po kliknutí: přepnutí, u čekajícího schválení otevření Nastavení, u nedostupné nic.
pub fn login_click(availability: Result<(), LoginUnavailable>, status: LoginItem) -> LoginClick {
    match (availability, status) {
        (Err(_), _) => LoginClick::Nothing,
        (Ok(()), LoginItem::Off) => LoginClick::Register,
        (Ok(()), LoginItem::On) => LoginClick::Unregister,
        (Ok(()), LoginItem::NeedsApproval) => LoginClick::OpenSettings,
    }
}

#[cfg(test)]
mod tests {
    use awp_macos::{LoginItem, LoginUnavailable};

    use super::*;

    const OK: Result<(), LoginUnavailable> = Ok(());

    #[test]
    fn menu_when_on() {
        assert_eq!(
            login_menu(OK, LoginItem::On),
            LoginMenu {
                text: "Spouštět po přihlášení",
                enabled: true,
                checked: true
            }
        );
    }

    #[test]
    fn menu_when_off() {
        assert_eq!(
            login_menu(OK, LoginItem::Off),
            LoginMenu {
                text: "Spouštět po přihlášení",
                enabled: true,
                checked: false
            }
        );
    }

    #[test]
    fn menu_when_needs_approval() {
        assert_eq!(
            login_menu(OK, LoginItem::NeedsApproval),
            LoginMenu {
                text: "Spouštět po přihlášení – povolit v Nastavení",
                enabled: true,
                checked: false
            }
        );
    }

    #[test]
    fn menu_for_translocated() {
        assert_eq!(
            login_menu(Err(LoginUnavailable::Translocated), LoginItem::On),
            LoginMenu {
                text: "Spouštět po přihlášení (nejdřív přesuňte do Aplikací)",
                enabled: false,
                checked: false
            }
        );
    }

    #[test]
    fn menu_for_dev_build() {
        assert_eq!(
            login_menu(Err(LoginUnavailable::NotBundle), LoginItem::Off),
            LoginMenu {
                text: "Spouštět po přihlášení (jen v sestavené aplikaci)",
                enabled: false,
                checked: false
            }
        );
    }

    #[test]
    fn click_toggles() {
        assert_eq!(login_click(OK, LoginItem::Off), LoginClick::Register);
        assert_eq!(login_click(OK, LoginItem::On), LoginClick::Unregister);
    }

    #[test]
    fn click_when_needs_approval_opens_settings() {
        assert_eq!(
            login_click(OK, LoginItem::NeedsApproval),
            LoginClick::OpenSettings
        );
    }

    #[test]
    fn click_when_unavailable_does_nothing() {
        assert_eq!(
            login_click(Err(LoginUnavailable::Translocated), LoginItem::On),
            LoginClick::Nothing
        );
        assert_eq!(
            login_click(Err(LoginUnavailable::NotBundle), LoginItem::Off),
            LoginClick::Nothing
        );
    }

    #[test]
    fn menu_follows_status_not_click() {
        // Registrace selhala: stav zůstal Off, položka se odškrtne, i když ji Tauri po kliknutí zaškrtlo.
        assert!(!login_menu(OK, LoginItem::Off).checked);
    }
}
