//! Spouštění po přihlášení mimo sestavenou aplikaci.

#[cfg(target_os = "macos")]
#[test]
fn status_does_not_panic_outside_bundle() {
    // Testovací binárka není v .app; stav se musí přečíst bez pádu (hodnota nezáleží).
    let _ = awp_macos::login_item_status();
}
