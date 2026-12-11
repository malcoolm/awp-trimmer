//! Pozadí jednoho displeje přes `NSWorkspace`.

use std::path::{Path, PathBuf};

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSImageScaling, NSScreen, NSWorkspace, NSWorkspaceDesktopImageAllowClippingKey,
    NSWorkspaceDesktopImageScalingKey,
};
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};

use crate::MacError;
use crate::displays::screen_display_id;

/// Nastaví obrázek jako pozadí displeje `system_id` bez změny měřítka (obrázek má mít přesně
/// rozlišení displeje). Zrcadlený displej (`mirror_of` je vyplněné) nemá vlastní obrazovku
/// a vrátí `DisplayNotFound`; pozadí se nastavuje displeji, který zrcadlí. Cesta k obrázku
/// musí být absolutní a vést na čitelný soubor.
pub fn set_wallpaper(mtm: MainThreadMarker, system_id: u32, image: &Path) -> Result<(), MacError> {
    if !image.is_absolute() {
        return Err(MacError::RelativePath(image.to_path_buf()));
    }
    let is_readable_file = image.is_file() && std::fs::File::open(image).is_ok();
    if !is_readable_file {
        return Err(MacError::FileNotReadable(image.to_path_buf()));
    }
    let screen = screen(mtm, system_id)?;
    let url = NSURL::from_file_path(image)
        .ok_or_else(|| MacError::FileNotReadable(image.to_path_buf()))?;
    let scaling = NSNumber::new_usize(NSImageScaling::ScaleNone.0);
    let clipping = NSNumber::new_bool(false);
    // SAFETY: klíče jsou statické konstanty AppKit, které existují po celou dobu běhu programu.
    let (scaling_key, clipping_key) = unsafe {
        (
            NSWorkspaceDesktopImageScalingKey,
            NSWorkspaceDesktopImageAllowClippingKey,
        )
    };
    let values: [&AnyObject; 2] = [&scaling, &clipping];
    let options: Retained<NSDictionary<NSString, AnyObject>> =
        NSDictionary::from_slices(&[scaling_key, clipping_key], &values);
    // SAFETY: `options` obsahuje jen klíče z dokumentace NSWorkspace s hodnotami očekávaného
    // typu (NSNumber), `url` je souborová URL a `screen` je platná obrazovka z hlavního vlákna.
    unsafe {
        NSWorkspace::sharedWorkspace()
            .setDesktopImageURL_forScreen_options_error(&url, &screen, &options)
    }
    .map_err(|err| MacError::Api(err.localizedDescription().to_string()))
}

/// Soubor, který je teď pozadím displeje `system_id`; `None`, když systém žádný nehlásí.
/// Pro zrcadlený displej vrátí `DisplayNotFound` (viz `set_wallpaper`).
pub fn current_wallpaper(
    mtm: MainThreadMarker,
    system_id: u32,
) -> Result<Option<PathBuf>, MacError> {
    let screen = screen(mtm, system_id)?;
    Ok(NSWorkspace::sharedWorkspace()
        .desktopImageURLForScreen(&screen)
        .and_then(|url| url.to_file_path()))
}

fn screen(mtm: MainThreadMarker, system_id: u32) -> Result<Retained<NSScreen>, MacError> {
    NSScreen::screens(mtm)
        .iter()
        .find(|screen| screen_display_id(screen) == Some(system_id))
        .ok_or(MacError::DisplayNotFound(system_id))
}
