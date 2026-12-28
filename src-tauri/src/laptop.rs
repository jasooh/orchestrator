//! What only a laptop has: the icon in the menu bar, starting with the
//! computer, and going on without a window.

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Builder, Manager, WindowEvent, Wry};
use tauri_plugin_autostart::MacosLauncher;

use crate::{background, folder, key, sync, DATABASE};

/// Given when the computer starts the app, which then stays out of the way.
const HIDDEN_START: &str = "--hidden";

pub fn open_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        // Whatever fails here leaves the window as it was.
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// The icon in the menu bar.
fn tray(app: &AppHandle) -> tauri::Result<()> {
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let menu = Menu::with_items(
        app,
        &[
            &item("open", "Open")?,
            &item("check", "Check now")?,
            &item("quit", "Quit")?,
        ],
    )?;
    let mut tray = TrayIconBuilder::new().tooltip("Planner").menu(&menu);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.on_menu_event(|app, event| match event.id().as_ref() {
        "open" => open_window(app),
        "check" => {
            let app = app.clone();
            // What went wrong shows in the window.
            tauri::async_runtime::spawn(async move { background::check(&app).await.err() });
        }
        _ => app.exit(0),
    })
    .build(app)?;
    Ok(())
}

pub fn add(app: Builder<Wry>) -> Builder<Wry> {
    app
        // Has to be the first one.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| open_window(app)))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![HIDDEN_START]),
        ))
        .plugin(tauri_plugin_notification::init())
        .on_window_event(|window, event| {
            // Checks and alerts go on without it.
            if let (WindowEvent::CloseRequested { api, .. }, "main") = (event, window.label()) {
                if window.hide().is_ok() {
                    api.prevent_close();
                }
            }
        })
        .setup(|app| {
            let existing = folder(app.handle())
                .map_err(|_| "the app has no folder")?
                .join(DATABASE)
                .exists();
            app.manage(key::load_or_create(existing)?);
            tray(app.handle())?;
            if !std::env::args().any(|a| a == HIDDEN_START) {
                open_window(app.handle());
            }
            tauri::async_runtime::spawn(background::run(app.handle().clone()));
            tauri::async_runtime::spawn(sync::run(app.handle().clone()));
            Ok(())
        })
}
