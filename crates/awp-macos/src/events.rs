//! Systémové události, na které aplikace reaguje: změna sestavy displejů, přepnutí plochy
//! (Space) a probuzení. Doručují se v hlavním vlákně, dokud běží jeho smyčka událostí.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::Rc;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSWorkspace,
    NSWorkspaceActiveSpaceDidChangeNotification, NSWorkspaceDidWakeNotification,
};
use objc2_core_graphics::{
    CGDirectDisplayID, CGDisplayChangeSummaryFlags, CGDisplayRegisterReconfigurationCallback,
    CGDisplayRemoveReconfigurationCallback,
};
use objc2_foundation::{NSNotification, NSNotificationName, NSObjectProtocol, NSOperationQueue};

/// Událost systému.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemEvent {
    /// Změnila se konfigurace displejů (připojení, odpojení, rozlišení, otočení, uspořádání).
    DisplaysChanged,
    /// Uživatel přepnul plochu (Space).
    SpaceChanged,
    /// Mac se probudil ze spánku.
    Woke,
}

type Handler = Rc<dyn Fn(SystemEvent)>;

/// Registrace hlídání událostí; zrušením (`Drop`) se hlídání ukončí.
pub struct Watcher {
    observers: Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
    /// Kontext callbacku CoreGraphics; adresa musí zůstat stejná, proto `Box`.
    cg_context: Box<Handler>,
}

/// Začne hlídat události; `handler` se volá v hlavním vlákně.
pub fn watch(mtm: MainThreadMarker, handler: impl Fn(SystemEvent) + 'static) -> Watcher {
    let _ = mtm;
    let handler: Handler = Rc::new(handler);
    let cg_context = Box::new(Rc::clone(&handler));
    // SAFETY: `on_reconfiguration` odpovídá typu callbacku; `cg_context` žije v `Watcher`
    // a registrace se v `Drop` zruší dřív, než se uvolní. Registrace z hlavního vlákna
    // doručuje callbacky do jeho smyčky událostí, kde žije i `Rc`.
    unsafe {
        CGDisplayRegisterReconfigurationCallback(
            Some(on_reconfiguration),
            context_ptr(&cg_context),
        );
    }
    // SAFETY: statické konstanty AppKit, platné po celou dobu běhu programu.
    let (space_changed, woke) = unsafe {
        (
            NSWorkspaceActiveSpaceDidChangeNotification,
            NSWorkspaceDidWakeNotification,
        )
    };
    let observers = [
        (space_changed, SystemEvent::SpaceChanged),
        (woke, SystemEvent::Woke),
    ]
    .into_iter()
    .map(|(name, event)| observe(name, event, Rc::clone(&handler)))
    .collect();
    Watcher {
        observers,
        cg_context,
    }
}

fn observe(
    name: &NSNotificationName,
    event: SystemEvent,
    handler: Handler,
) -> Retained<ProtocolObject<dyn NSObjectProtocol>> {
    let block = RcBlock::new(move |_: NonNull<NSNotification>| handler(event));
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: fronta je hlavní fronta, blok se tedy volá jen v hlavním vlákně, kde žije `Rc`
    // s handlerem (blok proto nemusí být Send). `obj` je None (všechny zdroje).
    unsafe {
        center.addObserverForName_object_queue_usingBlock(
            Some(name),
            None,
            Some(&NSOperationQueue::mainQueue()),
            &block,
        )
    }
}

fn context_ptr(context: &Handler) -> *mut c_void {
    std::ptr::from_ref(context).cast_mut().cast()
}

unsafe extern "C-unwind" fn on_reconfiguration(
    _display: CGDirectDisplayID,
    flags: CGDisplayChangeSummaryFlags,
    user_info: *mut c_void,
) {
    if flags.contains(CGDisplayChangeSummaryFlags::BeginConfigurationFlag) || user_info.is_null() {
        return;
    }
    // SAFETY: `user_info` je ukazatel z `context_ptr` na `Handler` v `Watcher::cg_context`,
    // který žije, dokud je callback registrovaný.
    let handler = unsafe { &*user_info.cast::<Handler>() };
    handler(SystemEvent::DisplaysChanged);
}

impl Drop for Watcher {
    fn drop(&mut self) {
        // SAFETY: stejný callback a kontext jako při registraci.
        unsafe {
            CGDisplayRemoveReconfigurationCallback(
                Some(on_reconfiguration),
                context_ptr(&self.cg_context),
            );
        }
        let center = NSWorkspace::sharedWorkspace().notificationCenter();
        for observer in &self.observers {
            // SAFETY: `observer` vrátil `addObserverForName…` na tomtéž centru.
            unsafe { center.removeObserver(observer.as_ref()) };
        }
    }
}

/// Spustí smyčku událostí hlavního vlákna (pro `awp-probe`; aplikace má vlastní smyčku).
pub fn run_main_loop(mtm: MainThreadMarker) -> ! {
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.run();
    std::process::exit(0)
}
