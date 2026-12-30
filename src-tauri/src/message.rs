use serde::Serialize;

/// Everything the backend tells the user. The interface translates the codes, so each new
/// one also needs an entry under `messages` in src/i18n.ts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Message {
    InternalError,
    DatabaseError,
    AutostartUnknown,
    AutostartFailed,
    ShortcutTaken,
    QueryTooLong,
    InvalidLimit,
    ItemDeleted,
    FileMissing,
    ClipboardBusy,
    ClipboardRetrying,
    WindowError,
    PasteNoTarget,
    #[cfg(target_os = "windows")]
    PasteNoInput,
    PasteFocusChanged,
    #[cfg(target_os = "macos")]
    PasteNoPermission,
    PasteFailed,
}
