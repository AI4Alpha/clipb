//! OS focus checks and paste shortcuts. No application text is read.
use crate::message::Message;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(target_os = "windows")]
pub use windows::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub pid: u32,
    #[cfg(target_os = "windows")]
    pub window: isize,
}

pub enum Foreground {
    External(Target),
    Ours,
    #[cfg(target_os = "windows")]
    Tray,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PasteResult {
    Sent,
    #[cfg(target_os = "windows")]
    NoInput,
    FocusChanged,
    #[cfg(target_os = "macos")]
    MissingPermission,
    Failed,
}

impl PasteResult {
    /// What the user should know when the paste did not happen.
    pub fn notice(&self) -> Option<Message> {
        Some(match self {
            Self::Sent => return None,
            #[cfg(target_os = "windows")]
            Self::NoInput => Message::PasteNoInput,
            Self::FocusChanged => Message::PasteFocusChanged,
            #[cfg(target_os = "macos")]
            Self::MissingPermission => Message::PasteNoPermission,
            Self::Failed => Message::PasteFailed,
        })
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod unsupported {
    use super::*;
    pub fn foreground() -> Foreground {
        Foreground::Ours
    }
    pub fn available() -> bool {
        false
    }
    pub fn request_permission(_identifier: &str) -> bool {
        false
    }
    pub fn send(_target: Target, _still_current: impl Fn() -> bool) -> PasteResult {
        PasteResult::Failed
    }
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub use unsupported::*;
