mod clipboard;
mod message;
mod paste;
mod store;
mod tray;

use auto_launch::{AutoLaunch, AutoLaunchBuilder};
use base64::Engine as _;
use clipboard::{CaptureTracker, Format};
use message::Message;
use serde::Serialize;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use store::{Entry, HistoryPage, Store};
use tauri::{tray::TrayIconBuilder, Emitter, Manager, State};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

const DATABASE: &str = "history.sqlite3";
const SHORTCUT: &str = "CommandOrControl+Shift+V";
/// Passed to the app by the login item so startup can stay silent.
const AUTOSTART_FLAG: &str = "--autostart";
/// Bundle identifier up to December 2026; its data and login item are taken over.
const OLD_IDENTIFIER: &str = "com.clipb.desktop";

struct Engine {
    store: Store,
    clipboard: Option<arboard::Clipboard>,
    tracker: CaptureTracker,
    paused: bool,
    monitor_error: Option<Message>,
    shortcut_error: Option<Message>,
    auto_paste: bool,
    keep_format: bool,
    paste_available: bool,
    paste_notice: Option<Message>,
    paste_target: Option<paste::Target>,
}

struct AppState(Mutex<Engine>);
struct PasteSequence(AtomicU64);
struct Autostart(AutoLaunch);

/// Builds the login-item entry for this executable.
///
/// `set_bundle_identifiers` is the part that matters on macOS: it writes
/// `AssociatedBundleIdentifiers` into the Launch Agent plist, which is how System Settings
/// knows the entry belongs to Clipb. Without it the login item is shown as a bare Unix
/// executable with a generic icon.
fn build_autostart(app: &tauri::App) -> Result<AutoLaunch, Box<dyn std::error::Error>> {
    let exe = std::env::current_exe()?.canonicalize()?;
    Ok(AutoLaunchBuilder::new()
        .set_app_name(&app.package_info().name)
        .set_app_path(&exe.to_string_lossy())
        .set_args(&[AUTOSTART_FLAG])
        .set_bundle_identifiers(&[app.config().identifier.clone()])
        .set_macos_launch_mode(auto_launch::MacOSLaunchMode::LaunchAgent)
        .build()?)
}

/// Moves the history of the previous identifier along, once. Falls back to the old folder
/// rather than starting with an empty history when it cannot be moved.
fn adopt_old_data(dir: PathBuf) -> PathBuf {
    let old = dir.with_file_name(OLD_IDENTIFIER);
    if dir.join(DATABASE).exists() || !old.join(DATABASE).exists() {
        return dir;
    }
    // Only succeeds for an empty folder, which would block the move on Windows.
    let _ = std::fs::remove_dir(&dir);
    match std::fs::rename(&old, &dir) {
        Ok(()) => dir,
        Err(_) => old,
    }
}

/// System Settings finds the app behind a login item through this identifier.
#[cfg(target_os = "macos")]
fn update_login_item(app: &tauri::App) {
    let Ok(home) = app.path().home_dir() else {
        return;
    };
    let plist = home
        .join("Library/LaunchAgents")
        .join(format!("{}.plist", app.package_info().name));
    if let Ok(text) = std::fs::read_to_string(&plist) {
        if text.contains(OLD_IDENTIFIER) {
            let text = text.replace(OLD_IDENTIFIER, &app.config().identifier);
            let _ = std::fs::write(&plist, text);
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AppStatus {
    paused: bool,
    total: usize,
    /// 0 keeps everything.
    limit: usize,
    disk_bytes: u64,
    image_bytes: u64,
    shortcut: &'static str,
    shortcut_error: Option<Message>,
    monitor_error: Option<Message>,
    auto_paste: bool,
    keep_format: bool,
    paste_available: bool,
    paste_notice: Option<Message>,
    autostart: bool,
    autostart_error: Option<Message>,
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn lock(state: &AppState) -> Result<std::sync::MutexGuard<'_, Engine>, Message> {
    state.0.lock().map_err(|_| Message::InternalError)
}

fn db_error(_: rusqlite::Error) -> Message {
    // Never include clipboard contents or SQL parameters in errors sent to the UI.
    Message::DatabaseError
}

/// The OS login item is the only source of truth for autostart, so it is read live:
/// a copy in the database would go stale once the user edits the system login items.
fn status(app: &tauri::AppHandle, engine: &Engine) -> Result<AppStatus, Message> {
    let (autostart, autostart_error) = match app.state::<Autostart>().0.is_enabled() {
        Ok(enabled) => (enabled, None),
        // A soft field: a failed check must not blank out the whole window.
        Err(_) => (false, Some(Message::AutostartUnknown)),
    };
    Ok(AppStatus {
        paused: engine.paused,
        total: engine.store.count().map_err(db_error)?,
        limit: engine.store.limit,
        disk_bytes: engine.store.disk_bytes(),
        image_bytes: engine.store.image_bytes().map_err(db_error)?,
        shortcut: SHORTCUT,
        shortcut_error: engine.shortcut_error,
        monitor_error: engine.monitor_error,
        auto_paste: engine.auto_paste,
        keep_format: engine.keep_format,
        paste_available: paste::available(),
        paste_notice: engine.paste_notice,
        autostart,
        autostart_error,
    })
}

fn notify(app: &tauri::AppHandle) {
    let _ = app.emit("history-changed", ());
}

fn show_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        #[cfg(target_os = "macos")]
        {
            let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
            let _ = app.show();
        }
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        let _ = window.emit("focus-search", ());
    }
}

/// Leaves only the menu bar icon: no window, no Dock icon, and on macOS focus goes back
/// to the app the user came from.
fn retreat_to_tray(app: &tauri::AppHandle) -> tauri::Result<()> {
    for window in app.webview_windows().values() {
        window.hide()?;
    }
    #[cfg(target_os = "macos")]
    {
        app.hide()?;
        app.set_activation_policy(tauri::ActivationPolicy::Accessory)?;
    }
    Ok(())
}

/// Closes one window; once none is left, the app retreats entirely.
fn dismiss(app: &tauri::AppHandle, label: &str) -> tauri::Result<()> {
    let main_open = app
        .get_webview_window("main")
        .is_some_and(|window| window.is_visible().unwrap_or(false));
    if label == tray::PANEL && main_open {
        tray::hide_panel(app);
        return Ok(());
    }
    retreat_to_tray(app)
}

#[tauri::command]
fn get_status(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<AppStatus, Message> {
    let engine = lock(&state)?;
    status(&app, &engine)
}

#[tauri::command]
fn search_history(
    state: State<'_, AppState>,
    query: String,
    offset: usize,
) -> Result<HistoryPage, Message> {
    if query.len() > 4096 {
        return Err(Message::QueryTooLong);
    }
    lock(&state)?.store.search(&query, offset).map_err(db_error)
}

/// Untrusted markup from other apps: the UI reads styles from it and never displays it.
#[tauri::command]
fn get_html(state: State<'_, AppState>, id: i64) -> Result<Option<String>, Message> {
    let html = lock(&state)?.store.html(id).map_err(db_error)?;
    Ok(html.map(|html| String::from_utf8_lossy(&html).into_owned()))
}

/// A data URL, or `None` for items without a picture.
#[tauri::command]
fn get_thumbnail(state: State<'_, AppState>, id: i64) -> Result<Option<String>, Message> {
    let thumbnail = lock(&state)?.store.thumbnail(id).map_err(db_error)?;
    Ok(thumbnail.map(|png| {
        let encoded = base64::engine::general_purpose::STANDARD.encode(png);
        format!("data:image/png;base64,{encoded}")
    }))
}

/// Picks an entry from the tray panel: copy it, step aside, then paste if enabled.
#[tauri::command]
fn pick_item(app: tauri::AppHandle, id: i64) -> Result<(), Message> {
    select_tray_item(&app, id)
}

#[tauri::command]
fn open_main(app: tauri::AppHandle) {
    tray::hide_panel(&app);
    show_window(&app);
}

#[tauri::command]
fn quit(app: tauri::AppHandle) {
    app.exit(0);
}

#[tauri::command]
fn copy_item(app: tauri::AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), Message> {
    write_history_to_clipboard(&state, id)?;
    notify(&app);
    Ok(())
}

fn write_history_to_clipboard(state: &AppState, id: i64) -> Result<Option<i64>, Message> {
    let mut engine = lock(state)?;
    let entry = engine.store.entry(id).map_err(|_| Message::ItemDeleted)?;
    if let Entry::Files(paths) = &entry {
        if !paths.iter().all(|path| std::path::Path::new(path).exists()) {
            return Err(Message::FileMissing);
        }
    }
    if engine.clipboard.is_none() {
        engine.clipboard = Some(arboard::Clipboard::new().map_err(|_| Message::ClipboardBusy)?);
    }
    let keep_format = engine.keep_format;
    let clipboard = engine.clipboard.as_mut().unwrap();
    let written = match &entry {
        Entry::Text(text, format) if keep_format && *format != Format::default() => {
            clipboard::write_formatted(clipboard, text, format)
        }
        Entry::Text(text, _) => clipboard.set_text(text).is_ok(),
        Entry::Files(paths) => clipboard.set().file_list(paths).is_ok(),
        Entry::Image(png) => clipboard::write_png(clipboard, png),
    };
    if !written {
        return Err(Message::ClipboardBusy);
    }
    engine.monitor_error = None;
    let revision = clipboard::revision();
    engine.tracker.accept(revision, Some(entry.fingerprint()));
    engine.store.touch(id, now()).map_err(db_error)?;
    Ok(revision)
}

fn remember_target(engine: &mut Engine) {
    match paste::foreground() {
        paste::Foreground::External(target) => engine.paste_target = Some(target),
        // Our own panel has focus while the user picks; the target is the app before it.
        paste::Foreground::Ours => {}
        #[cfg(target_os = "windows")]
        paste::Foreground::Tray => {}
    }
}

/// Remembers why the last paste fell back to a plain copy; `None` clears it.
fn paste_notice(app: &tauri::AppHandle, message: Option<Message>) {
    if let Ok(mut engine) = lock(&app.state::<AppState>()) {
        engine.paste_notice = message;
    }
    notify(app);
}

fn select_tray_item(app: &tauri::AppHandle, id: i64) -> Result<(), Message> {
    let state = app.state::<AppState>();
    let (auto_paste, target) = {
        let engine = lock(&state)?;
        (engine.auto_paste, engine.paste_target)
    };
    let sequence = app
        .state::<PasteSequence>()
        .0
        .fetch_add(1, Ordering::SeqCst)
        + 1;
    let clipboard_revision = write_history_to_clipboard(&state, id)?;
    // Focus has to return to the target before the paste shortcut can reach it.
    retreat_to_tray(app).map_err(|_| Message::WindowError)?;
    if !auto_paste {
        paste_notice(app, None);
        return Ok(());
    }
    let Some(target) = target else {
        paste_notice(app, Some(Message::PasteNoTarget));
        return Ok(());
    };
    let app = app.clone();
    std::thread::Builder::new()
        .name("paste-selection".into())
        .spawn(move || {
            if app.state::<PasteSequence>().0.load(Ordering::SeqCst) != sequence
                || clipboard::revision() != clipboard_revision
            {
                return;
            }
            let enabled = lock(&app.state::<AppState>()).is_ok_and(|engine| engine.auto_paste);
            if !enabled {
                return;
            }
            let outcome = paste::send(target, || {
                app.state::<PasteSequence>().0.load(Ordering::SeqCst) == sequence
                    && clipboard::revision() == clipboard_revision
            });
            if app.state::<PasteSequence>().0.load(Ordering::SeqCst) == sequence {
                paste_notice(&app, outcome.notice());
            }
        })
        .map_err(|_| Message::PasteFailed)?;
    Ok(())
}

#[tauri::command]
fn set_auto_paste(app: tauri::AppHandle, enabled: bool) -> Result<(), Message> {
    let state = app.state::<AppState>();
    let mut engine = lock(&state)?;
    engine
        .store
        .set_setting("auto_paste", if enabled { "true" } else { "false" })
        .map_err(db_error)?;
    engine.auto_paste = enabled;
    engine.paste_notice = None;
    drop(engine);
    app.state::<PasteSequence>()
        .0
        .fetch_add(1, Ordering::SeqCst);
    notify(&app);
    Ok(())
}

/// Applies to saving and to copying back, so switching it off always yields plain text.
#[tauri::command]
fn set_keep_format(app: tauri::AppHandle, enabled: bool) -> Result<(), Message> {
    let state = app.state::<AppState>();
    let mut engine = lock(&state)?;
    engine
        .store
        .set_setting("keep_format", if enabled { "true" } else { "false" })
        .map_err(db_error)?;
    engine.keep_format = enabled;
    drop(engine);
    notify(&app);
    Ok(())
}

#[tauri::command]
fn set_autostart(app: tauri::AppHandle, enabled: bool) -> Result<(), Message> {
    let state = app.state::<Autostart>();
    if enabled {
        state.0.enable()
    } else {
        state.0.disable()
    }
    // Never surface the executable path or registry key to the UI.
    .map_err(|_| Message::AutostartFailed)?;
    notify(&app);
    Ok(())
}

#[tauri::command]
fn request_paste_permission(app: tauri::AppHandle) -> bool {
    let available = paste::request_permission(&app.config().identifier);
    if let Ok(mut engine) = lock(&app.state::<AppState>()) {
        engine.paste_available = available;
    }
    notify(&app);
    available
}

fn change_paused(app: &tauri::AppHandle, paused: bool) -> Result<(), Message> {
    let state = app.state::<AppState>();
    let mut engine = lock(&state)?;
    engine
        .store
        .set_setting("paused", if paused { "true" } else { "false" })
        .map_err(db_error)?;
    engine.paused = paused;
    // Resume begins at the current revision; content copied while paused stays private.
    engine.tracker.accept(clipboard::revision(), None);
    engine.monitor_error = None;
    drop(engine);
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(tray::tooltip(paused)));
    }
    notify(app);
    Ok(())
}

#[tauri::command]
fn set_paused(app: tauri::AppHandle, paused: bool) -> Result<(), Message> {
    change_paused(&app, paused)
}

#[tauri::command]
fn delete_item(app: tauri::AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), Message> {
    lock(&state)?.store.delete(id).map_err(db_error)?;
    notify(&app);
    Ok(())
}

#[tauri::command]
fn clear_history(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<(), Message> {
    lock(&state)?.store.clear().map_err(db_error)?;
    notify(&app);
    Ok(())
}

#[tauri::command]
fn set_limit(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    limit: usize,
) -> Result<(), Message> {
    if limit > store::MAX_LIMIT {
        return Err(Message::InvalidLimit);
    }
    lock(&state)?.store.set_limit(limit).map_err(db_error)?;
    notify(&app);
    Ok(())
}

#[tauri::command]
fn hide_window(window: tauri::WebviewWindow) -> Result<(), Message> {
    dismiss(window.app_handle(), window.label()).map_err(|_| Message::WindowError)
}

enum Captured {
    Nothing,
    /// Data or an error state changed, so the UI has to refresh.
    Changed,
    /// Has to be encoded before it can be stored.
    Image(clipboard::RawImage),
}

fn capture(engine: &mut Engine) -> Captured {
    let revision = clipboard::revision();
    if engine.paused {
        engine.tracker.accept(revision, None);
        return Captured::Nothing;
    }
    if !engine.tracker.changed(revision) {
        return Captured::Nothing;
    }
    let previous_error = engine.monitor_error.take();
    match capture_changed(engine, revision) {
        Ok(Captured::Nothing) if previous_error.is_some() => Captured::Changed,
        Ok(captured) => captured,
        Err(message) => {
            engine.monitor_error = Some(message);
            if engine.monitor_error == previous_error {
                Captured::Nothing
            } else {
                Captured::Changed
            }
        }
    }
}

fn capture_changed(engine: &mut Engine, revision: Option<i64>) -> Result<Captured, Message> {
    if clipboard::is_concealed() {
        engine.tracker.accept(revision, None);
        return Ok(Captured::Nothing);
    }
    if engine.clipboard.is_none() {
        engine.clipboard = Some(arboard::Clipboard::new().map_err(|_| Message::ClipboardRetrying)?);
    }
    let clip = clipboard::read(engine.clipboard.as_mut().unwrap(), engine.keep_format)
        .map_err(|_| Message::ClipboardRetrying)?;
    // If another app wrote during the read, retry instead of marking the wrong revision as saved.
    if clipboard::revision() != revision {
        return Ok(Captured::Nothing);
    }
    let entry = match clip {
        None => {
            engine.tracker.accept(revision, None);
            return Ok(Captured::Nothing);
        }
        Some(clipboard::Clip::Image(image)) => {
            engine.tracker.accept(revision, None);
            return Ok(Captured::Image(image));
        }
        Some(clipboard::Clip::Text(text, format)) => Entry::Text(text, format),
        Some(clipboard::Clip::Files(paths)) => Entry::Files(paths),
    };
    let digest = entry.fingerprint();
    if engine.tracker.duplicate_without_revision(revision, &digest) {
        return Ok(Captured::Nothing);
    }
    let changed = match entry {
        Entry::Text(text, format) => engine.store.record_text(&text, format, now()),
        Entry::Files(paths) => engine.store.record_files(paths, now()),
        Entry::Image(_) => Ok(false),
    }
    .map_err(db_error)?;
    engine.tracker.accept(revision, Some(digest));
    Ok(if changed {
        Captured::Changed
    } else {
        Captured::Nothing
    })
}

/// Encodes without holding the lock, so a large screenshot never stalls the window.
fn store_image(app: &tauri::AppHandle, raw: clipboard::RawImage) -> bool {
    let copied_at = now();
    let Some(image) = clipboard::encode(raw) else {
        return false;
    };
    let state = app.state::<AppState>();
    let Ok(mut engine) = lock(&state) else {
        return false;
    };
    if engine.paused {
        return false;
    }
    match engine.store.record_image(image, copied_at) {
        Ok(changed) => changed,
        Err(error) => {
            engine.monitor_error = Some(db_error(error));
            true
        }
    }
}

pub fn run() {
    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_window(app)
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, event| {
                    if event.state() == ShortcutState::Pressed {
                        show_window(app);
                    }
                })
                .build(),
        )
        .setup(|app| {
            let dir = adopt_old_data(app.path().app_data_dir()?);
            std::fs::create_dir_all(&dir)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
            }
            let store = Store::open(&dir.join(DATABASE))?;
            let paused = store.setting("paused")?.as_deref() == Some("true");
            let keep_format = store.setting("keep_format")?.as_deref() != Some("false");
            let auto_paste = store.setting("auto_paste")?.as_deref() != Some("false");
            let shortcut_error = app
                .global_shortcut()
                .register(SHORTCUT)
                .err()
                .map(|_| Message::ShortcutTaken);
            app.manage(AppState(Mutex::new(Engine {
                store,
                clipboard: None,
                tracker: CaptureTracker::default(),
                paused,
                monitor_error: None,
                shortcut_error,
                auto_paste,
                keep_format,
                paste_available: paste::available(),
                paste_notice: None,
                paste_target: None,
            })));
            app.manage(PasteSequence(AtomicU64::new(0)));
            app.manage(tray::PanelState::default());
            // A Launch Agent needs no extra system permission; the AppleScript route would
            // prompt for Automation access just to register a login item.
            app.manage(Autostart(build_autostart(app)?));
            #[cfg(target_os = "macos")]
            update_login_item(app);

            TrayIconBuilder::with_id("main")
                .icon(tauri::image::Image::from_bytes(
                    if cfg!(target_os = "macos") {
                        include_bytes!("../icons/tray.png")
                    } else {
                        include_bytes!("../icons/32x32.png")
                    },
                )?)
                .icon_as_template(cfg!(target_os = "macos"))
                .tooltip(tray::tooltip(paused))
                .on_tray_icon_event(tray::on_event)
                .build(app)?;

            // Otherwise "reopen windows when logging back in" starts the app without the
            // autostart flag and pops up the main window; the login item is the only starter.
            #[cfg(target_os = "macos")]
            if let Some(main_thread) = objc2::MainThreadMarker::new() {
                objc2_app_kit::NSApplication::sharedApplication(main_thread)
                    .disableRelaunchOnLogin();
            }

            // The window is hidden in tauri.conf.json so a login-item start never flashes it.
            // Any other launch shows it here instead.
            if std::env::args().any(|arg| arg == AUTOSTART_FLAG) {
                // The runtime activates every app at launch; hand focus straight back.
                retreat_to_tray(app.handle())?;
            } else {
                show_window(app.handle());
            }

            let handle = app.handle().clone();
            std::thread::Builder::new()
                .name("clipboard-monitor".into())
                .spawn(move || loop {
                    let (captured, permission_changed) = lock(&handle.state::<AppState>())
                        .map(|mut engine| {
                            remember_target(&mut engine);
                            let available = paste::available();
                            let permission_changed = available != engine.paste_available;
                            engine.paste_available = available;
                            (capture(&mut engine), permission_changed)
                        })
                        .unwrap_or((Captured::Nothing, false));
                    let changed = match captured {
                        Captured::Nothing => false,
                        Captured::Changed => true,
                        Captured::Image(raw) => store_image(&handle, raw),
                    } || permission_changed;
                    if changed {
                        notify(&handle);
                    }
                    std::thread::sleep(Duration::from_millis(500));
                })?;
            Ok(())
        })
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. }
                if dismiss(window.app_handle(), window.label()).is_ok() =>
            {
                api.prevent_close();
            }
            tauri::WindowEvent::Focused(false) if window.label() == tray::PANEL => {
                tray::hide_panel(window.app_handle());
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            search_history,
            get_html,
            get_thumbnail,
            copy_item,
            pick_item,
            open_main,
            quit,
            set_paused,
            delete_item,
            clear_history,
            set_limit,
            hide_window,
            set_auto_paste,
            set_keep_format,
            request_paste_permission,
            set_autostart
        ])
        .build(tauri::generate_context!())
        .expect("Clipb could not start");
    // The runtime defaults to a regular Dock app and would override LSUIElement at launch.
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    app.run(|_app, _event| {
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Reopen { .. } = _event {
            show_window(_app);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_moves_to_the_new_identifier_once() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join(OLD_IDENTIFIER);
        let new = root.path().join("dev.ai4a.clipb");
        assert_eq!(adopt_old_data(new.clone()), new);
        std::fs::create_dir(&old).unwrap();
        std::fs::write(old.join(DATABASE), "old").unwrap();
        std::fs::write(old.join("history.sqlite3-wal"), "wal").unwrap();
        std::fs::create_dir(&new).unwrap();
        assert_eq!(adopt_old_data(new.clone()), new);
        assert_eq!(std::fs::read(new.join(DATABASE)).unwrap(), b"old");
        assert!(new.join("history.sqlite3-wal").exists());
        assert!(!old.exists());
        // An existing new history is never replaced.
        std::fs::create_dir(&old).unwrap();
        std::fs::write(old.join(DATABASE), "older").unwrap();
        assert_eq!(adopt_old_data(new.clone()), new);
        assert_eq!(std::fs::read(new.join(DATABASE)).unwrap(), b"old");
    }
}
