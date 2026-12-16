//! Spouštění aplikace po přihlášení přes `SMAppService.mainAppService` (macOS 13+).

use std::ffi::OsStr;
use std::path::Path;

use objc2_service_management::{SMAppService, SMAppServiceStatus};

use crate::MacError;

/// Stav spouštění po přihlášení podle systému.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginItem {
    /// Aplikace se po přihlášení spustí.
    On,
    /// Aplikace se po přihlášení nespustí.
    Off,
    /// Registrovaná, ale uživatel ji musí povolit v Nastavení → Přihlašovací položky.
    NeedsApproval,
}

/// Proč spouštění po přihlášení nejde nastavit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginUnavailable {
    /// Gatekeeper aplikaci spustil z dočasné kopie (`AppTranslocation`), protože nebyla
    /// přesunutá z místa stažení; registrace by po restartu ukazovala na neexistující cestu.
    Translocated,
    /// Binárka neleží v `.app` (např. `cargo xtask dev`), `SMAppService` nemá bundle.
    NotBundle,
}

/// Zda jde spouštění po přihlášení nastavit pro binárku `exe`: musí ležet
/// v `<název>.app/Contents/MacOS/` a nesmí být přemístěná Gatekeeperem. Nevolá systém.
pub fn login_availability(exe: &Path) -> Result<(), LoginUnavailable> {
    if exe
        .components()
        .any(|c| c.as_os_str() == "AppTranslocation")
    {
        return Err(LoginUnavailable::Translocated);
    }
    let macos = exe.parent();
    let contents = macos.and_then(Path::parent);
    let bundle = contents.and_then(Path::parent);
    let in_bundle = macos.and_then(Path::file_name) == Some(OsStr::new("MacOS"))
        && contents.and_then(Path::file_name) == Some(OsStr::new("Contents"))
        && bundle.and_then(Path::extension) == Some(OsStr::new("app"));
    if in_bundle {
        Ok(())
    } else {
        Err(LoginUnavailable::NotBundle)
    }
}

/// Současný stav spouštění po přihlášení. Neregistrovaná i nenalezená služba je `Off`.
pub fn login_item_status() -> LoginItem {
    // SAFETY: `mainAppService` je třídní metoda bez argumentů a `status` instanční metoda
    // bez argumentů na platném objektu, který vrátila; obě jsou dostupné od macOS 13
    // (aplikace podporuje 14+).
    let status = unsafe { SMAppService::mainAppService().status() };
    match status {
        SMAppServiceStatus::Enabled => LoginItem::On,
        SMAppServiceStatus::RequiresApproval => LoginItem::NeedsApproval,
        _ => LoginItem::Off,
    }
}

/// Zapne (`true`) nebo vypne spouštění po přihlášení a vrátí stav po změně.
pub fn set_login_item(enabled: bool) -> Result<LoginItem, MacError> {
    // SAFETY: `mainAppService` je třídní metoda bez argumentů (macOS 13+); registrace
    // i odregistrace se volají na platném objektu, který vrátila, a chybu vracejí v `Result`.
    let result = unsafe {
        let service = SMAppService::mainAppService();
        if enabled {
            service.registerAndReturnError()
        } else {
            service.unregisterAndReturnError()
        }
    };
    result.map_err(|err| MacError::Api(err.localizedDescription().to_string()))?;
    Ok(login_item_status())
}

/// Otevře Nastavení systému → Obecné → Přihlašovací položky.
pub fn open_login_items_settings() {
    // SAFETY: třídní metoda bez argumentů, dostupná od macOS 13 (aplikace podporuje 14+).
    unsafe { SMAppService::openSystemSettingsLoginItems() };
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn bundled_app_is_available() {
        let exe = Path::new("/Applications/AWP Trimmer.app/Contents/MacOS/awp-trimmer");
        assert_eq!(login_availability(exe), Ok(()));
    }

    #[test]
    fn app_in_home_folder_is_available() {
        let exe = Path::new("/Users/mira/Downloads/AWP Trimmer.app/Contents/MacOS/awp-trimmer");
        assert_eq!(login_availability(exe), Ok(()));
    }

    #[test]
    fn translocated_app_is_unavailable() {
        let exe = Path::new(
            "/private/var/folders/xy/abc/T/AppTranslocation/1234-ABCD/d/AWP Trimmer.app/Contents/MacOS/awp-trimmer",
        );
        assert_eq!(login_availability(exe), Err(LoginUnavailable::Translocated));
    }

    #[test]
    fn bare_binary_is_unavailable() {
        let exe = Path::new("/Users/dev/awp-trimmer/target/debug/awp-trimmer");
        assert_eq!(login_availability(exe), Err(LoginUnavailable::NotBundle));
    }

    #[test]
    fn macos_folder_outside_app_is_unavailable() {
        let exe = Path::new("/tmp/Contents/MacOS/awp-trimmer");
        assert_eq!(login_availability(exe), Err(LoginUnavailable::NotBundle));
    }
}
