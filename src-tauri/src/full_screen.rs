//! Full screen on macOS. The frontend collapses the strip it keeps for the traffic lights while the main window
//! is full screen. Resize events arrive during or after the animation, but macOS shows the traffic lights as soon
//! as leaving full screen starts, so a strip that waited for them came back late and the buttons covered the
//! sidebar header for a moment. AppKit's notifications come before each animation, so the strip changes with it
//! both ways: it collapses when entering starts, as macOS hides the buttons, and comes back when leaving starts.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSWindowWillEnterFullScreenNotification, NSWindowWillExitFullScreenNotification,
};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSNotificationName};
use tauri::{Emitter, Runtime, WebviewWindow};

/// Tells the window whether it is about to be full screen; the payload is a boolean.
pub const FULL_SCREEN_EVENT: &str = "window-full-screen";

/// Sends `FULL_SCREEN_EVENT` to `window` when it starts entering full screen and when it starts leaving it.
pub fn observe<R: Runtime>(window: &WebviewWindow<R>) {
    let ns_window = match window.ns_window() {
        Ok(ns_window) => ns_window,
        Err(error) => {
            log::error!("could not follow full screen: {error}");
            return;
        }
    };
    // SAFETY: Tauri returns the window's live `NSWindow`, an Objective-C object, and it outlives this call.
    let ns_window = unsafe { &*ns_window.cast::<AnyObject>() };
    // SAFETY: AppKit's notification names are constant strings, defined for the life of the process.
    let (entering, leaving) = unsafe {
        (
            NSWindowWillEnterFullScreenNotification,
            NSWindowWillExitFullScreenNotification,
        )
    };
    on_notification(ns_window, entering, window, true);
    on_notification(ns_window, leaving, window, false);
}

/// Sends `full_screen` to `window` every time `ns_window` posts `name`.
fn on_notification<R: Runtime>(
    ns_window: &AnyObject,
    name: &NSNotificationName,
    window: &WebviewWindow<R>,
    full_screen: bool,
) {
    let window = window.clone();
    let send = RcBlock::new(move |_: NonNull<NSNotification>| {
        if let Err(error) = window.emit_to(window.label(), FULL_SCREEN_EVENT, full_screen) {
            log::error!("could not report full screen to the window: {error}");
        }
    });
    let center = NSNotificationCenter::defaultCenter();
    // SAFETY: `ns_window` is the `NSWindow` that posts these notifications. With no queue, AppKit runs the block
    // on the main thread, where it posts window notifications, and emitting a Tauri event is safe there. The
    // center keeps the observer registered for the window's life (closing the main window quits the app), so
    // the returned token is not needed to keep it alive.
    unsafe {
        center.addObserverForName_object_queue_usingBlock(Some(name), Some(ns_window), None, &send);
    }
}
