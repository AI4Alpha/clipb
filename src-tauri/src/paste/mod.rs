//! OS focus checks and paste shortcuts. No application text is read through accessibility.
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
    NoInput,
    FocusChanged,
    #[cfg(target_os = "macos")]
    MissingPermission,
    Failed,
}

impl PasteResult {
    pub fn message(&self) -> &'static str {
        match self {
            Self::Sent => "已复制并粘贴",
            Self::NoInput => "已复制；未检测到可编辑的输入框，可手动粘贴",
            Self::FocusChanged => "已复制；输入窗口已切换，请手动粘贴",
            #[cfg(target_os = "macos")]
            Self::MissingPermission => "已复制；请先允许辅助功能权限以自动粘贴",
            Self::Failed => "已复制；目标应用未能接收自动粘贴，可手动粘贴",
        }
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
    pub fn request_permission() -> bool {
        false
    }
    pub fn send(_target: Target, _still_current: impl Fn() -> bool) -> PasteResult {
        PasteResult::Failed
    }
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub use unsupported::*;
