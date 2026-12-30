use super::{Foreground, PasteResult, Target};
use core_foundation::{
    base::TCFType,
    boolean::CFBoolean,
    dictionary::{CFDictionary, CFDictionaryRef},
    string::{CFString, CFStringRef},
};
use core_graphics::{
    event::{CGEvent, CGEventFlags, CGEventTapLocation},
    event_source::{CGEventSource, CGEventSourceStateID},
};
use std::{sync::Once, time::Duration};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;
    static kAXTrustedCheckOptionPrompt: CFStringRef;
}

pub fn available() -> bool {
    // Reads existing permission only; background checks never prompt the user.
    unsafe { AXIsProcessTrusted() }
}

/// Asks for the accessibility permission.
///
/// The app is not signed with a certificate, so macOS ties the permission to one exact
/// build. After an update the old entry still looks enabled in System Settings but no longer
/// applies, and it keeps the new build from being granted. Dropping our own entry first
/// makes the request start clean. That happens once per run, so that asking again cannot
/// remove an entry the user is just about to switch on.
///
/// macOS does not reliably show its own prompt, so the settings page is opened as well.
pub fn request_permission(identifier: &str) -> bool {
    if available() {
        return true;
    }
    // A bare development binary must not reset the installed app's permission.
    let bundled = std::env::current_exe()
        .is_ok_and(|exe| exe.to_string_lossy().contains(".app/Contents/MacOS/"));
    static RESET: Once = Once::new();
    if bundled {
        RESET.call_once(|| {
            let _ = std::process::Command::new("/usr/bin/tccutil")
                .args(["reset", "Accessibility", identifier])
                .output();
        });
    }
    let trusted = unsafe {
        let key = CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt);
        let options = CFDictionary::from_CFType_pairs(&[(key, CFBoolean::true_value())]);
        AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef())
    };
    if !trusted {
        let _ = std::process::Command::new("/usr/bin/open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
            .status();
    }
    trusted
}

pub fn foreground() -> Foreground {
    objc2::rc::autoreleasepool(|_| {
        let pid = objc2_app_kit::NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .and_then(|app| u32::try_from(app.processIdentifier()).ok());
        match pid {
            Some(pid) if pid != std::process::id() => Foreground::External(Target { pid }),
            _ => Foreground::Ours,
        }
    })
}

/// Waits for focus to return to `target` after our panel hides.
fn regained_focus(target: Target) -> bool {
    for _ in 0..50 {
        if matches!(foreground(), Foreground::External(current) if current == target) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

/// Sends Command+V to the app the user came from. The focused control is deliberately not
/// inspected: Electron apps, browsers and many editors do not describe it through
/// accessibility, and Command+V is harmless where nothing accepts text.
pub fn send(target: Target, still_current: impl Fn() -> bool) -> PasteResult {
    if !available() {
        return PasteResult::MissingPermission;
    }
    if !regained_focus(target) {
        return PasteResult::FocusChanged;
    }
    // The app is frontmost slightly before its text field accepts keys again.
    std::thread::sleep(Duration::from_millis(100));
    let Ok(source) = CGEventSource::new(CGEventSourceStateID::Private) else {
        return PasteResult::Failed;
    };
    let Ok(down) = CGEvent::new_keyboard_event(source.clone(), 9, true) else {
        return PasteResult::Failed;
    };
    let Ok(up) = CGEvent::new_keyboard_event(source, 9, false) else {
        return PasteResult::Failed;
    };
    down.set_flags(CGEventFlags::CGEventFlagCommand);
    up.set_flags(CGEventFlags::CGEventFlagCommand);
    if !matches!(foreground(), Foreground::External(current) if current == target)
        || !still_current()
    {
        return PasteResult::FocusChanged;
    }
    // Posted like a real key press; some apps ignore events addressed to their process.
    down.post(CGEventTapLocation::HID);
    up.post(CGEventTapLocation::HID);
    PasteResult::Sent
}
