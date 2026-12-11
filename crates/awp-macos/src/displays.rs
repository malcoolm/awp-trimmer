//! Výpis displejů přes CoreGraphics, jména z AppKit (`NSScreen`).

use std::collections::HashMap;

use awp_core::display::{
    Display, DisplayIdentity, PixelSize, PointRect, Rotation, SizeMm, orient_pixels, physical_size,
};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::NSScreen;
use objc2_core_graphics::{
    CGDirectDisplayID, CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayIsBuiltin,
    CGDisplayMirrorsDisplay, CGDisplayMode, CGDisplayModelNumber, CGDisplayRotation,
    CGDisplayScreenSize, CGDisplaySerialNumber, CGDisplayVendorNumber, CGError,
    CGGetOnlineDisplayList, kCGNullDirectDisplay,
};
use objc2_foundation::{NSNumber, NSString};

use crate::MacError;

/// Nejvíc displejů, které systém vrátí; víc jich k Macu připojit nejde.
const MAX_DISPLAYS: u32 = 32;

/// Všechny připojené displeje včetně zrcadlených, rozměry v zobrazené orientaci.
pub fn displays(mtm: MainThreadMarker) -> Result<Vec<Display>, MacError> {
    let names = screen_names(mtm);
    online_display_ids()?
        .into_iter()
        .map(|id| {
            let name = names
                .get(&id)
                .cloned()
                .unwrap_or_else(|| format!("Displej {id}"));
            display(id, name)
        })
        .collect()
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
