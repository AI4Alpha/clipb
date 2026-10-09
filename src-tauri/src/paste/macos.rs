use super::{Foreground, PasteResult, Target};
use core_foundation::{
    base::{CFType, CFTypeRef, TCFType},
    boolean::CFBoolean,
    dictionary::{CFDictionary, CFDictionaryRef},
    string::{CFString, CFStringRef},
};
use core_graphics::{
    event::{CGEvent, CGEventFlags},
    event_source::{CGEventSource, CGEventSourceStateID},
};
use std::ffi::c_void;

type AXElement = *const c_void;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;
    static kAXTrustedCheckOptionPrompt: CFStringRef;
    fn AXUIElementCreateApplication(pid: i32) -> AXElement;
    fn AXUIElementGetTypeID() -> usize;
    fn AXUIElementCopyAttributeValue(
        element: AXElement,
        attribute: CFStringRef,
        value: *mut CFTypeRef,
    ) -> i32;
    fn AXUIElementIsAttributeSettable(
        element: AXElement,
        attribute: CFStringRef,
        settable: *mut u8,
    ) -> i32;
    fn AXUIElementSetMessagingTimeout(element: AXElement, timeout: f32) -> i32;
}

pub fn available() -> bool {
    // Reads existing permission only; background checks never prompt the user.
    unsafe { AXIsProcessTrusted() }
}

pub fn request_permission() -> bool {
    unsafe {
        let key = CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt);
        let options = CFDictionary::from_CFType_pairs(&[(key, CFBoolean::true_value())]);
        AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef())
    }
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

fn attribute(element: AXElement, name: &str) -> Option<CFType> {
    let name = CFString::new(name);
    let mut value = std::ptr::null();
    // A successful Copy call transfers one retained reference to CFType's RAII guard.
    let result =
        unsafe { AXUIElementCopyAttributeValue(element, name.as_concrete_TypeRef(), &mut value) };
    if result == 0 && !value.is_null() {
        Some(unsafe { CFType::wrap_under_create_rule(value) })
    } else {
        None
    }
}

fn settable(element: AXElement, name: &str) -> bool {
    let name = CFString::new(name);
    let mut value = 0;
    unsafe {
        AXUIElementIsAttributeSettable(element, name.as_concrete_TypeRef(), &mut value) == 0
            && value != 0
    }
}

fn editable_focus(pid: u32) -> Option<CFType> {
    let raw = unsafe { AXUIElementCreateApplication(pid as i32) };
    if raw.is_null() {
        return None;
    }
    let application = unsafe { CFType::wrap_under_create_rule(raw) };
    unsafe {
        AXUIElementSetMessagingTimeout(application.as_CFTypeRef(), 0.25);
    }
    let focused = attribute(application.as_CFTypeRef(), "AXFocusedUIElement")?;
    if focused.type_of() != unsafe { AXUIElementGetTypeID() } {
        return None;
    }
    let element = focused.as_CFTypeRef();
    unsafe {
        AXUIElementSetMessagingTimeout(element, 0.25);
    }
    if attribute(element, "AXEnabled")
        .and_then(|value| value.downcast::<CFBoolean>())
        .is_some_and(|value| !bool::from(value))
    {
        return None;
    }
    let role = attribute(element, "AXRole")?
        .downcast::<CFString>()?
        .to_string();
    let editable = attribute(element, "AXEditable")
        .and_then(|value| value.downcast::<CFBoolean>())
        .map(bool::from);
    if editable == Some(false) {
        return None;
    }
    let text_role = matches!(role.as_str(), "AXTextField" | "AXTextArea" | "AXComboBox");
    if (text_role
        && (editable == Some(true)
            || settable(element, "AXValue")
            || settable(element, "AXSelectedText")))
        || (editable == Some(true) && settable(element, "AXSelectedText"))
    {
        Some(focused)
    } else {
        None
    }
}

pub fn send(target: Target, still_current: impl Fn() -> bool) -> PasteResult {
    if !available() {
        return PasteResult::MissingPermission;
    }
    if !matches!(foreground(), Foreground::External(current) if current == target) {
        return PasteResult::FocusChanged;
    }
    let Some(focus) = editable_focus(target.pid) else {
        return PasteResult::NoInput;
    };
    // Snapshot the original field before allowing the native menu to finish closing.
    std::thread::sleep(std::time::Duration::from_millis(180));
    let Ok(source) = CGEventSource::new(CGEventSourceStateID::Private) else {
        return PasteResult::Failed;
    };
    let Ok(down) = CGEvent::new_keyboard_event(source.clone(), 9, true) else {
        return PasteResult::Failed;
    };
    let Ok(up) = CGEvent::new_keyboard_event(source, 9, false) else {
        return PasteResult::Failed;
    };
    // Command+V goes only to the original process, and only while its input still has focus.
    down.set_flags(CGEventFlags::CGEventFlagCommand);
    up.set_flags(CGEventFlags::empty());
    if !matches!(foreground(), Foreground::External(current) if current == target)
        || editable_focus(target.pid).as_ref() != Some(&focus)
        || !still_current()
    {
        return PasteResult::FocusChanged;
    }
    down.post_to_pid(target.pid as i32);
    up.post_to_pid(target.pid as i32);
    PasteResult::Sent
}
