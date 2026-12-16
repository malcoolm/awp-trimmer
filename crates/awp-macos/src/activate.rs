//! Aktivace aplikace: přenese ji do popředí, aby panel nebo okno přijímaly klávesnici.

use objc2::MainThreadMarker;
use objc2_app_kit::NSApplication;

/// Aktivuje aplikaci. Aplikace „Accessory“ (bez Docku) se po kliknutí do menu v liště sama
/// neaktivuje; bez aktivace by panel otevřený z menu nepřijímal klávesnici.
pub fn activate_app(mtm: MainThreadMarker) {
    NSApplication::sharedApplication(mtm).activate();
}
