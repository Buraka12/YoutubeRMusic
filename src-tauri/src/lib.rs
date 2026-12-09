mod adblock;
mod state;
mod tray;

use state::AppState;
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder};

const YOUTUBE_MUSIC_URL: &str = "https://music.youtube.com";

/// Toggles the ad-blocker, persists `config.json`, updates the tray checkmark, and reloads the webview.
pub fn apply_adblock_toggle(app: &AppHandle) -> Result<bool, String> {
    let next = app.state::<AppState>().toggle_adblock()?;
    tray::sync_tray_check(app, next);
    reload_main_webview(app);
    Ok(next)
}

/// Explicitly sets the ad-blocker state, persists `config.json`, updates the tray checkmark, and reloads the webview.
pub fn apply_adblock_state(app: &AppHandle, enabled: bool) -> Result<bool, String> {
    let next = app.state::<AppState>().set_adblock_enabled(enabled)?;
    tray::sync_tray_check(app, next);
    reload_main_webview(app);
    Ok(next)
}

fn reload_main_webview(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.reload();
    }
}

#[tauri::command]
fn get_adblock_state(state: State<'_, AppState>) -> bool {
    state.is_adblock_enabled()
}

#[tauri::command]
fn toggle_adblock(app: AppHandle) -> Result<bool, String> {
    apply_adblock_toggle(&app)
}

#[tauri::command]
fn set_adblock_state(app: AppHandle, enabled: bool) -> Result<bool, String> {
    apply_adblock_state(&app, enabled)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let handle = app.handle();
            let app_state = AppState::load(handle);
            let initial_adblock = app_state.is_adblock_enabled();
            let adblock_flag = app_state.adblock_flag();

            app.manage(app_state);
            tray::setup_tray(handle, initial_adblock)?;

            let url: tauri::Url = YOUTUBE_MUSIC_URL
                .parse()
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;

            let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url))
                .title("YoutubeRMusic")
                .inner_size(1280.0, 800.0)
                .min_inner_size(800.0, 600.0)
                .center()
                .initialization_script(adblock::INIT_SCRIPT)
                .build()?;

            adblock::attach_network_filter(&window, adblock_flag)?;

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_adblock_state,
            toggle_adblock,
            set_adblock_state
        ])
        .run(tauri::generate_context!())
        .expect("error while running YoutubeRMusic");
}
