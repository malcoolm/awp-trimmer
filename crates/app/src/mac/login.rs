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
/// s důvodem v textu. `failed`: poslední změna z menu selhala (důvod je na stderr); ukáže se
/// v textu, dokud spouštění není zapnuté.
pub fn login_menu(
    availability: Result<(), LoginUnavailable>,
    status: LoginItem,
    failed: bool,
) -> LoginMenu {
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
        (Ok(()), LoginItem::On) => LoginMenu {
            text: LABEL,
            enabled: true,
            checked: true,
        },
        (Ok(()), _) if failed => LoginMenu {
            text: "Spouštět po přihlášení – změna selhala",
            enabled: true,
            checked: false,
        },
        (Ok(()), LoginItem::NeedsApproval) => LoginMenu {
            text: "Spouštět po přihlášení – povolit v Nastavení",
            enabled: true,
            checked: false,
        },
        (Ok(()), LoginItem::Off) => LoginMenu {
            text: LABEL,
            enabled: true,
            checked: false,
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
            login_menu(OK, LoginItem::On, false),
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
            login_menu(OK, LoginItem::Off, false),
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
            login_menu(OK, LoginItem::NeedsApproval, false),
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
            login_menu(Err(LoginUnavailable::Translocated), LoginItem::On, false),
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
            login_menu(Err(LoginUnavailable::NotBundle), LoginItem::Off, false),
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
    fn menu_after_failed_change() {
        assert_eq!(
            login_menu(OK, LoginItem::Off, true),
            LoginMenu {
                text: "Spouštět po přihlášení – změna selhala",
                enabled: true,
                checked: false
            }
        );
    }

    #[test]
    fn failure_hidden_once_on() {
        assert_eq!(
            login_menu(OK, LoginItem::On, true).text,
            "Spouštět po přihlášení"
        );
        assert!(login_menu(OK, LoginItem::On, true).checked);
    }

    #[test]
    fn failure_hidden_when_unavailable() {
        assert!(
            !login_menu(Err(LoginUnavailable::NotBundle), LoginItem::Off, true)
                .text
                .contains("selhala")
        );
    }
}
