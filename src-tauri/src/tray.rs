use crate::{lock, AppState};
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    Manager,
};

const PREVIEW_CHARS: usize = 45;

fn label(preview: &str) -> String {
    let single_line = preview.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = single_line.chars().filter(|c| !c.is_control());
    let mut label: String = chars.by_ref().take(PREVIEW_CHARS).collect();
    if chars.next().is_some() {
        label.push('…');
    }
    // Native menu implementations interpret a single & as a mnemonic.
    label.replace('&', "&&")
}

pub fn build(app: &tauri::AppHandle) -> Result<Menu<tauri::Wry>, Box<dyn std::error::Error>> {
    let state = app.state::<AppState>();
    let engine = lock(&state).map_err(std::io::Error::other)?;
    let recent = engine.store.recent_for_tray()?;
    let paused = engine.paused;
    let auto_paste = engine.auto_paste;
    let paste_available = engine.paste_available;
    let notice = engine.paste_notice.clone();
    drop(engine);

    let menu = Menu::new(app)?;
    let title = format!(
        "最近 {} 条 · 点击复制{}",
        recent.len(),
        if auto_paste && paste_available {
            "并粘贴"
        } else {
            ""
        }
    );
    menu.append(&MenuItem::with_id(
        app,
        "history-title",
        title,
        false,
        None::<&str>,
    )?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    if recent.is_empty() {
        menu.append(&MenuItem::with_id(
            app,
            "history-empty",
            "暂无历史，复制一段文字试试",
            false,
            None::<&str>,
        )?)?;
    }
    for (index, item) in recent.iter().enumerate() {
        menu.append(&MenuItem::with_id(
            app,
            format!("history:{}", item.id),
            format!("{}.  {}", index + 1, label(&item.preview)),
            true,
            None::<&str>,
        )?)?;
    }
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    if let Some(notice) = notice {
        menu.append(&MenuItem::with_id(
            app,
            "paste-notice",
            notice,
            false,
            None::<&str>,
        )?)?;
    }
    menu.append(&MenuItem::with_id(
        app,
        "show",
        "打开 Clipb · 搜索全部历史",
        true,
        None::<&str>,
    )?)?;
    menu.append(&CheckMenuItem::with_id(
        app,
        "auto-paste",
        "选中后自动粘贴",
        true,
        auto_paste,
        None::<&str>,
    )?)?;
    if cfg!(target_os = "macos") && !paste_available {
        menu.append(&MenuItem::with_id(
            app,
            "paste-permission",
            "允许自动粘贴（辅助功能权限）…",
            true,
            None::<&str>,
        )?)?;
    }
    menu.append(&MenuItem::with_id(
        app,
        "pause",
        if paused {
            "继续记录"
        } else {
            "暂停记录"
        },
        true,
        None::<&str>,
    )?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(
        app,
        "quit",
        "退出 Clipb",
        true,
        None::<&str>,
    )?)?;
    Ok(menu)
}

pub fn refresh(app: &tauri::AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(tray) = handle.tray_by_id("main") else {
            return;
        };
        match build(&handle) {
            Ok(menu) => {
                let _ = tray.set_menu(Some(menu));
            }
            Err(_) => {
                let _ = tray.set_tooltip(Some("Clipb · 历史菜单更新失败，可打开主窗口重试"));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_preview_is_one_line_unicode_safe_and_escapes_mnemonics() {
        assert_eq!(label("  中文\n第二行\tA&B\r\n "), "中文 第二行 A&&B");
        assert_eq!(label(&"🦀".repeat(46)), format!("{}…", "🦀".repeat(45)));
        assert_eq!(label("hello\0world"), "helloworld");
    }
}
