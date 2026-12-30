//! The menu bar icon and the small history panel it opens on either click.
use crate::{lock, remember_target, AppState};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconEvent},
    Emitter, Manager,
};

pub const PANEL: &str = "tray";
/// Matches the window size in tauri.conf.json.
const PANEL_SIZE: (f64, f64) = (300.0, 524.0);
const PANEL_GAP: f64 = 4.0;

#[derive(Default)]
pub struct PanelState(Mutex<Panel>);

#[derive(Default)]
struct Panel {
    hidden_at: Option<Instant>,
    /// The panel was open when the icon was pressed, so this click closes it.
    closing: bool,
}

/// Free of words, so the only native text needs no translation.
pub fn tooltip(paused: bool) -> &'static str {
    if paused {
        "Clipb ⏸"
    } else {
        "Clipb"
    }
}

pub fn hide_panel(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window(PANEL) else {
        return;
    };
    if window.is_visible().unwrap_or(false) && window.hide().is_ok() {
        if let Ok(mut panel) = app.state::<PanelState>().0.lock() {
            panel.hidden_at = Some(Instant::now());
        }
    }
}

/// A screen area in logical units.
#[derive(Clone, Copy)]
struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Area {
    fn center(self) -> (f64, f64) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }
    fn contains(self, (x, y): (f64, f64)) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

/// Centers the panel on the icon, below a top menu bar or above a bottom taskbar,
/// without leaving the screen.
fn panel_origin(icon: Area, screen: Area) -> (f64, f64) {
    let (width, height) = PANEL_SIZE;
    let left = screen.x + PANEL_GAP;
    let right = (screen.x + screen.width - width - PANEL_GAP).max(left);
    let x = (icon.center().0 - width / 2.0).clamp(left, right);
    let y = if icon.center().1 < screen.center().1 {
        icon.y + icon.height + PANEL_GAP
    } else {
        icon.y - height - PANEL_GAP
    };
    (x, y)
}

fn place_panel(window: &tauri::WebviewWindow, rect: tauri::Rect) -> tauri::Result<()> {
    for monitor in window.available_monitors()? {
        // Each display reports physical units in its own scale, so compare per display.
        let scale = monitor.scale_factor();
        let position = rect.position.to_logical::<f64>(scale);
        let size = rect.size.to_logical::<f64>(scale);
        let icon = Area {
            x: position.x,
            y: position.y,
            width: size.width,
            height: size.height,
        };
        let position = monitor.position().to_logical::<f64>(scale);
        let size = monitor.size().to_logical::<f64>(scale);
        let screen = Area {
            x: position.x,
            y: position.y,
            width: size.width,
            height: size.height,
        };
        if screen.contains(icon.center()) {
            let (x, y) = panel_origin(icon, screen);
            let origin = tauri::LogicalPosition::new(x, y);
            return if cfg!(target_os = "macos") {
                window.set_position(origin)
            } else {
                window.set_position(origin.to_physical::<f64>(scale))
            };
        }
    }
    Ok(())
}

fn show_panel(app: &tauri::AppHandle, rect: tauri::Rect) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window(PANEL) else {
        return Ok(());
    };
    place_panel(&window, rect)?;
    #[cfg(target_os = "macos")]
    app.show()?;
    window.show()?;
    window.set_focus()?;
    window.emit("panel-opened", ())
}

pub fn on_event(tray: &TrayIcon, event: TrayIconEvent) {
    let TrayIconEvent::Click {
        button: MouseButton::Left | MouseButton::Right,
        button_state,
        rect,
        ..
    } = event
    else {
        return;
    };
    let app = tray.app_handle();
    match button_state {
        MouseButtonState::Down => {
            if let Ok(mut engine) = lock(&app.state::<AppState>()) {
                remember_target(&mut engine);
            }
            let visible = app
                .get_webview_window(PANEL)
                .is_some_and(|window| window.is_visible().unwrap_or(false));
            if let Ok(mut panel) = app.state::<PanelState>().0.lock() {
                // Pressing the icon can take focus and hide the panel just before this event.
                panel.closing = visible
                    || panel
                        .hidden_at
                        .is_some_and(|at| at.elapsed() < Duration::from_millis(200));
            };
        }
        MouseButtonState::Up => {
            let closing = app
                .state::<PanelState>()
                .0
                .lock()
                .is_ok_and(|mut panel| std::mem::take(&mut panel.closing));
            if closing {
                let _ = crate::dismiss(app, PANEL);
            } else if show_panel(app, rect).is_err() {
                crate::show_window(app);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: f64, y: f64, width: f64, height: f64) -> Area {
        Area {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn panel_opens_beside_the_icon_and_stays_on_screen() {
        let screen = area(0.0, 0.0, 1440.0, 900.0);
        assert_eq!(
            panel_origin(area(1000.0, 0.0, 30.0, 24.0), screen),
            (865.0, 28.0)
        );
        // Near the right edge, and above a bottom taskbar.
        assert_eq!(
            panel_origin(area(1400.0, 860.0, 30.0, 40.0), screen),
            (1136.0, 332.0)
        );
        // On a second display to the left.
        let second = area(-1920.0, 0.0, 1920.0, 1080.0);
        assert_eq!(
            panel_origin(area(-1919.0, 0.0, 30.0, 24.0), second),
            (-1916.0, 28.0)
        );
    }
}
