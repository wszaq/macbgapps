//! macbgapps menu bar app: a tray icon that opens a popover with on/off
//! switches. A thin shell over the core `Inventory`, like the CLI.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use macbgapps_core::{Inventory, Item, Listing, RealHost, Switch};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Rect, WindowEvent};

/// When blur last hid the popover. A tray click right after a blur-hide
/// is the same click that caused the blur, so it must not show it again.
struct LastHide(Mutex<Option<Instant>>);

#[tauri::command]
async fn list_items() -> Result<Listing, String> {
    tauri::async_runtime::spawn_blocking(|| Inventory::new(&RealHost).list(None))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn apply_action(id: String, switch: String, on: bool) -> Result<Item, String> {
    let switch = match switch.as_str() {
        "active" => Switch::Active,
        "autostart" => Switch::Autostart,
        other => return Err(format!("unknown switch: {other}")),
    };
    tauri::async_runtime::spawn_blocking(move || {
        Inventory::new(&RealHost)
            .apply(&id, switch, on)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn toggle_popover(app: &AppHandle, rect: Rect) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    let hid_now = app
        .state::<LastHide>()
        .0
        .lock()
        .unwrap()
        .is_some_and(|t| t.elapsed() < Duration::from_millis(300));
    if hid_now || win.is_visible().unwrap_or(false) {
        let _ = win.hide();
        return;
    }
    let scale = win.scale_factor().unwrap_or(1.0);
    let pos: PhysicalPosition<f64> = rect.position.to_physical(scale);
    let size: PhysicalSize<f64> = rect.size.to_physical(scale);
    let width = win
        .outer_size()
        .map(|s| f64::from(s.width))
        .unwrap_or(380.0 * scale);
    let x = pos.x + size.width / 2.0 - width / 2.0;
    let _ = win.set_position(PhysicalPosition::new(x, pos.y + size.height));
    let _ = win.show();
    let _ = win.set_focus();
    let _ = app.emit("popover-shown", ());
}

fn main() {
    tauri::Builder::default()
        .manage(LastHide(Mutex::new(None)))
        .invoke_handler(tauri::generate_handler![list_items, apply_action])
        .on_window_event(|win, event| {
            if let WindowEvent::Focused(false) = event {
                let _ = win.hide();
                *win.state::<LastHide>().0.lock().unwrap() = Some(Instant::now());
                let _ = win.emit("popover-hidden", ());
            }
        })
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let menu = Menu::with_items(
                app,
                &[
                    &MenuItem::with_id(app, "refresh", "Refresh", true, None::<&str>)?,
                    &MenuItem::with_id(app, "quit", "Quit macbgapps", true, Some("CmdOrCtrl+Q"))?,
                ],
            )?;
            TrayIconBuilder::with_id("main")
                .icon_templated(Image::from_bytes(include_bytes!("../icons/tray.png"))?)
                .tooltip("macbgapps")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "refresh" => {
                        let _ = app.emit("refresh", ());
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        rect,
                        ..
                    } = event
                    {
                        toggle_popover(tray.app_handle(), rect);
                    }
                })
                .build(app)?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running macbgapps");
}
