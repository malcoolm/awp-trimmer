//! Výpis displejů přes CoreGraphics, jména z AppKit (`NSScreen`).

use std::collections::HashMap;

use awp_core::display::{
    Display, DisplayIdentity, PixelSize, PointRect, Rotation, SizeMm, orient_pixels, physical_size,
};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::NSScreen;
use objc2_core_foundation::{CFArray, CFBoolean, CFDictionary, CFRetained, CFString};
use objc2_core_graphics::{
    CGDirectDisplayID, CGDisplayBounds, CGDisplayCopyAllDisplayModes, CGDisplayCopyDisplayMode,
    CGDisplayIsBuiltin, CGDisplayMirrorsDisplay, CGDisplayMode, CGDisplayModelNumber,
    CGDisplayRotation, CGDisplayScreenSize, CGDisplaySerialNumber, CGDisplayVendorNumber, CGError,
    CGGetOnlineDisplayList, kCGDisplayShowDuplicateLowResolutionModes, kCGNullDirectDisplay,
};
use objc2_foundation::{NSNumber, NSString};

use crate::MacError;

/// Nejvíc displejů, které systém vrátí; víc jich k Macu připojit nejde.
const MAX_DISPLAYS: u32 = 32;

/// Všechny připojené displeje včetně zrcadlených, rozměry v zobrazené orientaci. Displej,
/// který nejde přečíst (neaktivní nebo uspaný bez režimu zobrazení, neznámé otočení), se
/// přeskočí, aby kvůli němu nezmizely ostatní.
pub fn displays(mtm: MainThreadMarker) -> Result<Vec<Display>, MacError> {
    let names = screen_names(mtm);
    Ok(readable_displays(online_display_ids()?, |id| {
        let name = names
            .get(&id)
            .cloned()
            .unwrap_or_else(|| format!("Displej {id}"));
        display(id, name)
    }))
}

fn readable_displays(
    ids: Vec<CGDirectDisplayID>,
    read: impl Fn(CGDirectDisplayID) -> Result<Display, MacError>,
) -> Vec<Display> {
    ids.into_iter().filter_map(|id| read(id).ok()).collect()
}

fn online_display_ids() -> Result<Vec<CGDirectDisplayID>, MacError> {
    let mut ids = vec![0; MAX_DISPLAYS as usize];
    let mut count = 0_u32;
    // SAFETY: `ids` má místo pro MAX_DISPLAYS položek a `count` je platný ukazatel na u32.
    let err = unsafe { CGGetOnlineDisplayList(MAX_DISPLAYS, ids.as_mut_ptr(), &mut count) };
    if err != CGError::Success {
        return Err(MacError::Api(format!("CGGetOnlineDisplayList: {err:?}")));
    }
    ids.truncate(count as usize);
    Ok(ids)
}

fn display(id: CGDirectDisplayID, name: String) -> Result<Display, MacError> {
    let bounds = CGDisplayBounds(id);
    let frame = PointRect {
        x: bounds.origin.x,
        y: bounds.origin.y,
        width: bounds.size.width,
        height: bounds.size.height,
    };
    let mode = CGDisplayCopyDisplayMode(id)
        .ok_or_else(|| MacError::Api(format!("displej {id} nemá režim zobrazení")))?;
    let raw_pixels = PixelSize {
        width: u32::try_from(CGDisplayMode::pixel_width(Some(&mode))).unwrap_or(u32::MAX),
        height: u32::try_from(CGDisplayMode::pixel_height(Some(&mode))).unwrap_or(u32::MAX),
    };
    let degrees = CGDisplayRotation(id);
    let rotation = Rotation::from_degrees(degrees)
        .ok_or_else(|| MacError::Api(format!("displej {id}: neznámé otočení {degrees}°")))?;
    let mm = CGDisplayScreenSize(id);
    let mirror = CGDisplayMirrorsDisplay(id);
    Ok(Display {
        system_id: id,
        identity: DisplayIdentity {
            vendor: CGDisplayVendorNumber(id),
            model: CGDisplayModelNumber(id),
            serial: CGDisplaySerialNumber(id),
        },
        name,
        builtin: CGDisplayIsBuiltin(id),
        pixel_size: orient_pixels(raw_pixels, &frame),
        native_pixels: native_pixels(id).map(|raw| orient_pixels(raw, &frame)),
        frame,
        rotation,
        physical_mm: physical_size(
            SizeMm {
                width: mm.width,
                height: mm.height,
            },
            &frame,
        ),
        mirror_of: (mirror != kCGNullDirectDisplay).then_some(mirror),
    })
}

/// Příznak nativního režimu panelu v `CGDisplayModeGetIOFlags` (`kDisplayModeNativeFlag`
/// z IOKit `IOGraphicsTypes.h`).
const DISPLAY_MODE_NATIVE_FLAG: u32 = 0x0200_0000;

/// Nativní rozlišení panelu v pixelech (v orientaci panelu): režim s příznakem nativního
/// režimu, jinak režim s nejvíc pixely. Vypisuje i HiDPI režimy, aby u Retiny byly vidět
/// skutečné pixely panelu.
fn native_pixels(id: CGDirectDisplayID) -> Option<PixelSize> {
    // SAFETY: klíč je statická konstanta CoreGraphics platná po celou dobu běhu programu.
    let key: &CFString = unsafe { kCGDisplayShowDuplicateLowResolutionModes };
    let options: CFRetained<CFDictionary<CFString, CFBoolean>> =
        CFDictionary::from_slices(&[key], &[CFBoolean::new(true)]);
    // SAFETY: `options` je slovník CFString → CFBoolean, jak funkce očekává.
    let modes = unsafe { CGDisplayCopyAllDisplayModes(id, Some(options.as_opaque())) }?;
    // SAFETY: CGDisplayCopyAllDisplayModes vrací pole objektů CGDisplayMode.
    let modes: &CFArray<CGDisplayMode> = unsafe { modes.cast_unchecked() };
    let size = |mode: &CGDisplayMode| PixelSize {
        width: u32::try_from(CGDisplayMode::pixel_width(Some(mode))).unwrap_or(0),
        height: u32::try_from(CGDisplayMode::pixel_height(Some(mode))).unwrap_or(0),
    };
    let all: Vec<_> = modes.iter().collect();
    all.iter()
        .find(|mode| CGDisplayMode::io_flags(Some(mode)) & DISPLAY_MODE_NATIVE_FLAG != 0)
        .or_else(|| {
            all.iter().max_by_key(|mode| {
                let s = size(mode);
                u64::from(s.width) * u64::from(s.height)
            })
        })
        .map(|mode| size(mode))
        .filter(|s| s.width > 0 && s.height > 0)
}

/// Systémové číslo displeje obrazovky (`NSScreenNumber` v `deviceDescription`).
pub(crate) fn screen_display_id(screen: &NSScreen) -> Option<CGDirectDisplayID> {
    let key = NSString::from_str("NSScreenNumber");
    let value = screen.deviceDescription().objectForKey(&key)?;
    let number: Retained<NSNumber> = value.downcast().ok()?;
    Some(number.unsignedIntValue())
}

fn screen_names(mtm: MainThreadMarker) -> HashMap<CGDirectDisplayID, String> {
    NSScreen::screens(mtm)
        .iter()
        .filter_map(|screen| {
            Some((
                screen_display_id(&screen)?,
                screen.localizedName().to_string(),
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(id: u32) -> Display {
        let frame = PointRect {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
        };
        Display {
            system_id: id,
            identity: DisplayIdentity {
                vendor: 1,
                model: 2,
                serial: id,
            },
            name: format!("Displej {id}"),
            builtin: false,
            pixel_size: PixelSize {
                width: 1920,
                height: 1080,
            },
            native_pixels: None,
            frame,
            rotation: Rotation::R0,
            physical_mm: None,
            mirror_of: None,
        }
    }

    /// Displej bez režimu zobrazení nebo s neznámým otočením (neaktivní, uspaný) se přeskočí,
    /// ostatní se vypíšou.
    #[test]
    fn unreadable_display_is_skipped() {
        let list = readable_displays(vec![1, 2, 3], |id| {
            if id == 2 {
                Err(MacError::Api("bez režimu".into()))
            } else {
                Ok(sample(id))
            }
        });
        assert_eq!(
            list.iter().map(|d| d.system_id).collect::<Vec<_>>(),
            vec![1, 3]
        );
    }
}
