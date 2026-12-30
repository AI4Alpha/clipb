use super::{Foreground, PasteResult, Target};
use windows::Win32::{
    Foundation::HWND,
    System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_MULTITHREADED,
    },
    UI::{
        Accessibility::{
            CUIAutomation, IUIAutomation, IUIAutomationValuePattern, UIA_EditControlTypeId,
            UIA_ValuePatternId,
        },
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
            KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
        },
        WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId, IsWindow, IsWindowVisible,
            SetForegroundWindow,
        },
    },
};

pub fn available() -> bool {
    true
}
pub fn request_permission(_identifier: &str) -> bool {
    true
}

pub fn foreground() -> Foreground {
    unsafe {
        let window = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        if pid == std::process::id() {
            if IsWindowVisible(window).as_bool() {
                Foreground::Ours
            } else {
                Foreground::Tray
            }
        } else if pid != 0 {
            Foreground::External(Target {
                pid,
                window: window.0 as isize,
            })
        } else {
            Foreground::Ours
        }
    }
}

struct ComGuard;
impl Drop for ComGuard {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}

pub fn send(target: Target, still_current: impl Fn() -> bool) -> PasteResult {
    // The native tray menu must release its temporary foreground window first.
    std::thread::sleep(std::time::Duration::from_millis(180));
    if !still_current() {
        return PasteResult::FocusChanged;
    }
    unsafe {
        let window = HWND(target.window as *mut _);
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        if !IsWindow(Some(window)).as_bool() || pid != target.pid {
            return PasteResult::FocusChanged;
        }
        match foreground() {
            // A Windows tray context menu temporarily owns foreground activation.
            Foreground::Tray => {
                if !SetForegroundWindow(window).as_bool() {
                    return PasteResult::FocusChanged;
                }
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
            Foreground::External(current) if current == target => {}
            _ => return PasteResult::FocusChanged,
        }
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return PasteResult::Failed;
        }
        let _com = ComGuard;
        let Ok(automation): windows::core::Result<IUIAutomation> =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
        else {
            return PasteResult::Failed;
        };
        let Ok(focus) = automation.GetFocusedElement() else {
            return PasteResult::NoInput;
        };
        if focus.CurrentProcessId().ok() != Some(target.pid as i32)
            || !focus
                .CurrentHasKeyboardFocus()
                .is_ok_and(|value| value.as_bool())
            || !focus.CurrentIsEnabled().is_ok_and(|value| value.as_bool())
        {
            return PasteResult::NoInput;
        }
        let writable = focus
            .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
            .is_ok_and(|pattern| {
                pattern
                    .CurrentIsReadOnly()
                    .is_ok_and(|value| !value.as_bool())
            });
        // Text edits normally expose ValuePattern; require evidence of editability.
        if !writable || focus.CurrentControlType().ok() != Some(UIA_EditControlTypeId) {
            return PasteResult::NoInput;
        }
        if !matches!(foreground(), Foreground::External(current) if current == target) {
            return PasteResult::FocusChanged;
        }
        let Ok(current_focus) = automation.GetFocusedElement() else {
            return PasteResult::FocusChanged;
        };
        if !automation
            .CompareElements(&focus, &current_focus)
            .is_ok_and(|value| value.as_bool())
        {
            return PasteResult::FocusChanged;
        }
        // Do not combine the paste shortcut with physically held modifiers.
        if [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
            .iter()
            .any(|key| GetAsyncKeyState(key.0 as i32) < 0)
        {
            return PasteResult::Failed;
        }
        let key = |vk: VIRTUAL_KEY, up: bool| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    dwFlags: if up {
                        KEYEVENTF_KEYUP
                    } else {
                        Default::default()
                    },
                    ..Default::default()
                },
            },
        };
        let events = [
            key(VK_CONTROL, false),
            key(VIRTUAL_KEY(0x56), false),
            key(VIRTUAL_KEY(0x56), true),
            key(VK_CONTROL, true),
        ];
        if !still_current() {
            return PasteResult::FocusChanged;
        }
        let sent = SendInput(&events, std::mem::size_of::<INPUT>() as i32);
        if sent == events.len() as u32 {
            PasteResult::Sent
        } else {
            // Release any synthetic keys if UIPI or another system restriction interrupted input.
            let releases = [key(VIRTUAL_KEY(0x56), true), key(VK_CONTROL, true)];
            if sent > 0 {
                SendInput(&releases, std::mem::size_of::<INPUT>() as i32);
            }
            PasteResult::Failed
        }
    }
}
