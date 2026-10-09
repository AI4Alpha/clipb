mod clipboard;
mod paste;
mod store;
mod tray;

use clipboard::CaptureTracker;
use serde::Serialize;
use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use store::{HistoryPage, Store};
use tauri::{
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager, State,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

const SHORTCUT: &str = "CommandOrControl+Shift+V";

struct Engine {
    store: Store,
    clipboard: Option<arboard::Clipboard>,
    tracker: CaptureTracker,
    paused: bool,
    monitor_error: Option<String>,
    shortcut_error: Option<String>,
    auto_paste: bool,
    paste_available: bool,
    paste_notice: Option<String>,
    paste_target: Option<paste::Target>,
}

struct AppState(Mutex<Engine>);
struct PasteSequence(AtomicU64);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AppStatus {
    paused: bool,
    total: usize,
    limit: usize,
    shortcut: &'static str,
    shortcut_error: Option<String>,
    monitor_error: Option<String>,
    auto_paste: bool,
    paste_available: bool,
    paste_notice: Option<String>,
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn lock(state: &AppState) -> Result<std::sync::MutexGuard<'_, Engine>, String> {
    state
        .0
        .lock()
        .map_err(|_| "后台状态异常，请退出并重新打开 Clipb".to_string())
}

fn db_error(_: rusqlite::Error) -> String {
    // Never include clipboard contents or SQL parameters in errors sent to the UI.
    "无法访问本地历史数据库，请检查磁盘空间或重新启动应用".into()
}

fn status(engine: &Engine) -> Result<AppStatus, String> {
    Ok(AppStatus {
        paused: engine.paused,
        total: engine.store.count().map_err(db_error)?,
        limit: engine.store.limit,
        shortcut: SHORTCUT,
        shortcut_error: engine.shortcut_error.clone(),
        monitor_error: engine.monitor_error.clone(),
        auto_paste: engine.auto_paste,
        paste_available: paste::available(),
        paste_notice: engine.paste_notice.clone(),
    })
}

fn notify(app: &tauri::AppHandle) {
    let _ = app.emit("history-changed", ());
    tray::refresh(app);
}

fn show_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        let _ = window.emit("focus-search", ());
    }
}

#[tauri::command]
fn get_status(state: State<'_, AppState>) -> Result<AppStatus, String> {
    let engine = lock(&state)?;
    status(&engine)
}

#[tauri::command]
fn search_history(
    state: State<'_, AppState>,
    query: String,
    offset: usize,
) -> Result<HistoryPage, String> {
    if query.len() > 4096 || offset > 10000 {
        return Err("搜索条件过长".into());
    }
    lock(&state)?.store.search(&query, offset).map_err(db_error)
}

#[tauri::command]
fn get_content(state: State<'_, AppState>, id: i64) -> Result<String, String> {
    lock(&state)?
        .store
        .content(id)
        .map_err(|_| "这条历史已被删除，请重新选择".into())
}

#[tauri::command]
fn copy_item(app: tauri::AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    write_history_to_clipboard(&state, id)?;
    notify(&app);
    Ok(())
}

fn write_history_to_clipboard(state: &AppState, id: i64) -> Result<Option<i64>, String> {
    let mut engine = lock(state)?;
    let content = engine
        .store
        .content(id)
        .map_err(|_| "这条历史已被删除".to_string())?;
    if engine.clipboard.is_none() {
        engine.clipboard = Some(
            arboard::Clipboard::new().map_err(|_| "暂时无法连接系统剪贴板，请重试".to_string())?,
        );
    }
    engine
        .clipboard
        .as_mut()
        .unwrap()
        .set_text(&content)
        .map_err(|_| "剪贴板暂时被占用，请再试一次".to_string())?;
    engine.monitor_error = None;
    let revision = clipboard::revision();
    engine
        .tracker
        .accept(revision, Some(store::fingerprint(&content)));
    engine.store.touch(id, now()).map_err(db_error)?;
    Ok(revision)
}

fn remember_target(engine: &mut Engine) {
    match paste::foreground() {
        paste::Foreground::External(target) => engine.paste_target = Some(target),
        paste::Foreground::Ours => engine.paste_target = None,
        #[cfg(target_os = "windows")]
        paste::Foreground::Tray => {}
    }
}

fn paste_notice(app: &tauri::AppHandle, message: &str) {
    if let Ok(mut engine) = lock(&app.state::<AppState>()) {
        engine.paste_notice = Some(message.into());
    }
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(message));
    }
    notify(app);
}

fn select_tray_item(app: &tauri::AppHandle, id: i64) -> Result<(), String> {
    let state = app.state::<AppState>();
    let (auto_paste, target) = {
        let mut engine = lock(&state)?;
        remember_target(&mut engine);
        (engine.auto_paste, engine.paste_target)
    };
    let sequence = app
        .state::<PasteSequence>()
        .0
        .fetch_add(1, Ordering::SeqCst)
        + 1;
    let clipboard_revision = write_history_to_clipboard(&state, id)?;
    if !auto_paste {
        paste_notice(app, "已复制");
        return Ok(());
    }
    let Some(target) = target else {
        paste_notice(app, "已复制；请在目标输入框中手动粘贴");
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
                paste_notice(&app, outcome.message());
            }
        })
        .map_err(|_| "内容已复制，但无法启动自动粘贴，请手动粘贴".to_string())?;
    Ok(())
}

#[tauri::command]
fn set_auto_paste(app: tauri::AppHandle, enabled: bool) -> Result<(), String> {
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

#[tauri::command]
fn request_paste_permission(app: tauri::AppHandle) -> bool {
    let available = paste::request_permission();
    if let Ok(mut engine) = lock(&app.state::<AppState>()) {
        engine.paste_available = available;
    }
    notify(&app);
    available
}

fn change_paused(app: &tauri::AppHandle, paused: bool) -> Result<(), String> {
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
        let _ = tray.set_tooltip(Some(if paused {
            "Clipb · 已暂停记录"
        } else {
            "Clipb · 正在记录"
        }));
    }
    notify(app);
    Ok(())
}

#[tauri::command]
fn set_paused(app: tauri::AppHandle, paused: bool) -> Result<(), String> {
    change_paused(&app, paused)
}

#[tauri::command]
fn delete_item(app: tauri::AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    lock(&state)?.store.delete(id).map_err(db_error)?;
    notify(&app);
    Ok(())
}

#[tauri::command]
fn clear_history(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    lock(&state)?.store.clear().map_err(db_error)?;
    notify(&app);
    Ok(())
}

#[tauri::command]
fn set_limit(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    limit: usize,
) -> Result<(), String> {
    if ![500, 1000, 5000, 10000].contains(&limit) {
        return Err("不支持的保留条数".into());
    }
    lock(&state)?.store.set_limit(limit).map_err(db_error)?;
    notify(&app);
    Ok(())
}

#[tauri::command]
fn hide_window(window: tauri::WebviewWindow) -> Result<(), String> {
    window.hide().map_err(|_| "无法隐藏窗口".into())
}

/// Return true only when data or an error state changed, keeping idle UI quiet.
fn capture(engine: &mut Engine) -> bool {
    let revision = clipboard::revision();
    if engine.paused {
        engine.tracker.accept(revision, None);
        return false;
    }
    if !engine.tracker.changed(revision) {
        return false;
    }
    let previous_error = engine.monitor_error.clone();
    let result = capture_changed(engine, revision);
    match result {
        Ok(changed) => {
            engine.monitor_error = None;
            changed || previous_error.is_some()
        }
        Err(message) => {
            engine.monitor_error = Some(message);
            engine.monitor_error != previous_error
        }
    }
}

fn capture_changed(engine: &mut Engine, revision: Option<i64>) -> Result<bool, String> {
    if clipboard::is_concealed() {
        engine.tracker.accept(revision, None);
        return Ok(false);
    }
    if engine.clipboard.is_none() {
        engine.clipboard = Some(
            arboard::Clipboard::new()
                .map_err(|_| "暂时无法连接剪贴板，正在自动重试".to_string())?,
        );
    }
    let text = match engine.clipboard.as_mut().unwrap().get_text() {
        Ok(text) => text,
        Err(arboard::Error::ContentNotAvailable) => {
            engine.tracker.accept(revision, None);
            return Ok(false);
        }
        Err(_) => return Err("剪贴板暂时不可读取，正在自动重试".into()),
    };
    // If another app wrote during the read, retry instead of marking the wrong revision as saved.
    if clipboard::revision() != revision {
        return Ok(false);
    }
    let digest = store::fingerprint(&text);
    if engine.tracker.duplicate_without_revision(revision, &digest) {
        return Ok(false);
    }
    let changed = engine.store.record(&text, now()).map_err(db_error)?;
    engine.tracker.accept(revision, Some(digest));
    Ok(changed)
}

pub fn run() {
    tauri::Builder::default()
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
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
            }
            let store = Store::open(&dir.join("history.sqlite3"))?;
            let paused = store.setting("paused")?.as_deref() == Some("true");
            let auto_paste = store.setting("auto_paste")?.as_deref() != Some("false");
            let shortcut_error = app
                .global_shortcut()
                .register(SHORTCUT)
                .err()
                .map(|_| "唤起快捷键被占用，可先通过菜单栏或托盘打开 Clipb".to_string());
            app.manage(AppState(Mutex::new(Engine {
                store,
                clipboard: None,
                tracker: CaptureTracker::default(),
                paused,
                monitor_error: None,
                shortcut_error,
                auto_paste,
                paste_available: paste::available(),
                paste_notice: None,
                paste_target: None,
            })));
            app.manage(PasteSequence(AtomicU64::new(0)));

            let menu = tray::build(app.handle())?;
            TrayIconBuilder::with_id("main")
                .icon(tauri::image::Image::from_bytes(
                    if cfg!(target_os = "macos") {
                        include_bytes!("../icons/tray.png")
                    } else {
                        include_bytes!("../icons/32x32.png")
                    },
                )?)
                .icon_as_template(cfg!(target_os = "macos"))
                .tooltip(if paused {
                    "Clipb · 已暂停记录"
                } else {
                    "Clipb · 正在记录"
                })
                .menu(&menu)
                .show_menu_on_left_click(true)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => show_window(app),
                    "auto-paste" => {
                        let enabled =
                            lock(&app.state::<AppState>()).map(|engine| !engine.auto_paste);
                        if enabled
                            .and_then(|enabled| set_auto_paste(app.clone(), enabled))
                            .is_err()
                        {
                            paste_notice(app, "无法保存自动粘贴设置，请重试");
                        }
                    }
                    "paste-permission" => {
                        request_paste_permission(app.clone());
                    }
                    "pause" => {
                        let paused = lock(&app.state::<AppState>())
                            .map(|engine| engine.paused)
                            .unwrap_or(false);
                        if change_paused(app, !paused).is_err() {
                            let _ = app.emit("app-error", "无法保存暂停状态，请重试");
                            show_window(app);
                        }
                    }
                    "quit" => app.exit(0),
                    id => {
                        if let Some(id) = id.strip_prefix("history:").and_then(|id| id.parse().ok())
                        {
                            if let Err(message) = select_tray_item(app, id) {
                                paste_notice(app, &message);
                            }
                        }
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    if matches!(
                        event,
                        TrayIconEvent::Click {
                            button_state: MouseButtonState::Down,
                            ..
                        }
                    ) {
                        if let Ok(mut engine) = lock(&tray.app_handle().state::<AppState>()) {
                            remember_target(&mut engine);
                        }
                    }
                    if let TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    } = event
                    {
                        show_window(tray.app_handle());
                    }
                })
                .build(app)?;

            let handle = app.handle().clone();
            std::thread::Builder::new()
                .name("clipboard-monitor".into())
                .spawn(move || loop {
                    let changed = lock(&handle.state::<AppState>())
                        .map(|mut engine| {
                            remember_target(&mut engine);
                            let available = paste::available();
                            let permission_changed = available != engine.paste_available;
                            engine.paste_available = available;
                            capture(&mut engine) || permission_changed
                        })
                        .unwrap_or(false);
                    if changed {
                        notify(&handle);
                    }
                    std::thread::sleep(Duration::from_millis(500));
                })?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.hide().is_ok() {
                    api.prevent_close();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            search_history,
            get_content,
            copy_item,
            set_paused,
            delete_item,
            clear_history,
            set_limit,
            hide_window,
            set_auto_paste,
            request_paste_permission
        ])
        .build(tauri::generate_context!())
        .expect("Clipb could not start")
        .run(|_app, _event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                show_window(_app);
            }
        });
}
