use tauri::{
    menu::{CheckMenuItem, CheckMenuItemBuilder, MenuBuilder, MenuItemBuilder, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, Wry,
};

const TRAY_ID: &str = "main-tray";
const MENU_TOGGLE_ADBLOCK: &str = "toggle_adblock";
const MENU_SHOW_HIDE: &str = "show_hide";
const MENU_QUIT: &str = "quit";

/// Holds a handle to the tray `CheckMenuItem` so its checked state stays synchronized across all toggles.
pub struct TrayState {
    pub adblock_item: CheckMenuItem<Wry>,
}

/// Builds and registers the system tray icon and menu.
pub fn setup_tray(app: &AppHandle, initial_adblock: bool) -> tauri::Result<()> {
    let adblock_item = CheckMenuItemBuilder::with_id(MENU_TOGGLE_ADBLOCK, "Ad-Blocker")
        .checked(initial_adblock)
        .build(app)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let show_hide_item = MenuItemBuilder::with_id(MENU_SHOW_HIDE, "Show / Hide").build(app)?;
    let quit_item = MenuItemBuilder::with_id(MENU_QUIT, "Quit").build(app)?;

    app.manage(TrayState {
        adblock_item: adblock_item.clone(),
    });

    let menu = MenuBuilder::new(app)
        .item(&adblock_item)
        .item(&separator)
        .item(&show_hide_item)
        .item(&quit_item)
        .build()?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("YoutubeRMusic")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        })
        .on_menu_event(|app_handle, event| match event.id().as_ref() {
            MENU_TOGGLE_ADBLOCK => {
                let _ = crate::apply_adblock_toggle(app_handle);
            }
            MENU_SHOW_HIDE => {
                toggle_main_window(app_handle);
            }
            MENU_QUIT => {
                app_handle.exit(0);
            }
            _ => {}
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}

/// Synchronizes the system tray checkmark with the current ad-blocker state.
pub fn sync_tray_check(app: &AppHandle, enabled: bool) {
    if let Some(tray_state) = app.try_state::<TrayState>() {
        let _ = tray_state.adblock_item.set_checked(enabled);
    }
}

fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn toggle_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        match window.is_visible() {
            Ok(true) => {
                let _ = window.hide();
            }
            _ => {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }
    }
}
