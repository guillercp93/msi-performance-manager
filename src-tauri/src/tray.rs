//! System tray integration for MSI Performance Manager.
//!
//! Provides a [`StatusNotifierItem`]-compatible tray icon (Wayland-safe via
//! Tauri 2.x `tray-icon` feature, which uses the `libappindicator`/`gtk3`
//! backend with `linux-ksni` support for native KDE/StatusNotifier).
//!
//! # Behaviour
//!
//! - **Left-click**: toggle main window visibility (show/hide).
//! - **Menu → Quick profiles**: switch between configured profiles.
//! - **Menu → Toggle Cooler Boost**: quick on/off toggle.
//! - **Menu → Quit**: exit the application entirely.
//! - **Close button**: hide to tray instead of quitting.
//!
//! # Icon
//!
//! The tray icon is loaded from the app's default window icon. In a
//! production build, a dedicated tray icon with colour variants for
//! different profile states would be used.

use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, Runtime, WindowEvent,
};

/// Set up the system tray with menu and event handlers.
///
/// Must be called from within the Tauri `setup` closure.
///
/// # Arguments
///
/// * `app` — Tauri app handle (available inside `setup`).
pub fn setup_tray<R: Runtime>(app: &AppHandle<R>) -> Result<(), Box<dyn std::error::Error>> {
    // Build menu items
    let show_hide = MenuItem::with_id(app, "toggle_show", "Show/Hide", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let profile_header = MenuItem::with_id(app, "profile_header", "Switch Profile", false, None::<&str>)?;
    let profile_balanced = MenuItem::with_id(app, "profile_balanced", "Balanced", true, None::<&str>)?;
    let profile_performance = MenuItem::with_id(app, "profile_performance", "Performance", true, None::<&str>)?;
    let profile_silent = MenuItem::with_id(app, "profile_silent", "Silent", true, None::<&str>)?;
    let separator2 = PredefinedMenuItem::separator(app)?;
    let toggle_cb = MenuItem::with_id(app, "toggle_cooler_boost", "Toggle Cooler Boost", true, None::<&str>)?;
    let separator3 = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &show_hide,
            &separator,
            &profile_header,
            &profile_balanced,
            &profile_performance,
            &profile_silent,
            &separator2,
            &toggle_cb,
            &separator3,
            &quit,
        ],
    )?;

    TrayIconBuilder::new()
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("MSI Performance Manager")
        .menu(&menu)
        .on_menu_event(|app, event| {
            match event.id.as_ref() {
                "toggle_show" => toggle_window(app),
                "toggle_cooler_boost" => {
                    // Quick toggle — the actual invoke is handled via IPC in the frontend
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.emit("tray-toggle-cb", ());
                    }
                }
                "profile_balanced" | "profile_performance" | "profile_silent" => {
                    let profile_name = event.id.as_ref().strip_prefix("profile_").unwrap_or("");
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.emit("tray-apply-profile", profile_name);
                    }
                }
                "quit" => {
                    app.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_window(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(())
}

/// Toggle the main window visibility.
///
/// If the window is visible, hide it (to tray). If hidden, show and focus it.
fn toggle_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
        } else {
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
}

/// Handle window close events — hide to tray instead of quitting.
///
/// Install this handler in the Tauri builder's `on_window_event`:
///
/// ```ignore
/// .on_window_event(|window, event| {
///     tray::on_window_event(window, &event);
/// })
/// ```
pub fn on_window_event<R: Runtime>(window: &tauri::Window<R>, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        // Hide the window instead of closing it
        let _ = window.hide();
        api.prevent_close();
    }
}
