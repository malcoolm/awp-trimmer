//! Na macOS připraví Tauri (konfigurace, ikony, oprávnění); jinde nic. Build skript běží
//! pro hostitele, který je v CI i lokálně shodný s cílem.

fn main() {
    #[cfg(target_os = "macos")]
    tauri_build::build();
}
