//! Okno „O aplikaci“: standardní panel macOS s vlastními údaji.

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSAboutPanelOptionApplicationName, NSAboutPanelOptionApplicationVersion, NSApplication,
};
use objc2_foundation::{NSDictionary, NSString};

/// Klíč autorských práv v panelu „O aplikaci“; AppKit pro něj nemá veřejnou konstantu
/// (dokumentace `orderFrontStandardAboutPanelWithOptions:` uvádí klíč „Copyright“).
const COPYRIGHT_KEY: &str = "Copyright";

/// Aktivuje aplikaci a otevře standardní panel „O aplikaci“ se jménem `name`, verzí
/// `version` a řádkem autorských práv `copyright`. Bez aktivace by se panel aplikace
/// „Accessory“ (bez Docku) otevřel za okny ostatních aplikací.
pub fn show_about_panel(mtm: MainThreadMarker, name: &str, version: &str, copyright: &str) {
    let app = NSApplication::sharedApplication(mtm);
    app.activate();
    // SAFETY: konstanty AppKitu jsou neměnné statické `NSString` platné po celý běh
    // aplikace; jen je čteme.
    let (name_key, version_key) = unsafe {
        (
            NSAboutPanelOptionApplicationName,
            NSAboutPanelOptionApplicationVersion,
        )
    };
    let copyright_key = NSString::from_str(COPYRIGHT_KEY);
    let values: [Retained<AnyObject>; 3] = [
        NSString::from_str(name).into(),
        NSString::from_str(version).into(),
        NSString::from_str(copyright).into(),
    ];
    let options: Retained<NSDictionary<NSString, AnyObject>> =
        NSDictionary::from_retained_objects(&[name_key, version_key, &copyright_key], &values);
    // SAFETY: slovník má klíče `NSAboutPanelOptionKey` (`NSString`) a hodnoty `NSString`,
    // jak metoda pro tyto klíče očekává; voláme v hlavním vlákně (`mtm`).
    unsafe { app.orderFrontStandardAboutPanelWithOptions(&options) };
}
