use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AppConfig {
    adblock_enabled: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            adblock_enabled: true,
        }
    }
}

/// Thread-safe application state shared across Tauri commands, tray events, and WebView2 hooks.
pub struct AppState {
    pub adblock_enabled: Arc<AtomicBool>,
    config_path: PathBuf,
}

impl AppState {
    /// Loads `config.json` from `app_config_dir()`, creating it with defaults if missing or invalid.
    pub fn load(app: &AppHandle) -> Self {
        let config_dir = app
            .path()
            .app_config_dir()
            .unwrap_or_else(|_| PathBuf::from("."));
        let config_path = config_dir.join("config.json");

        let config = fs::read_to_string(&config_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<AppConfig>(&raw).ok())
            .unwrap_or_default();

        let state = Self {
            adblock_enabled: Arc::new(AtomicBool::new(config.adblock_enabled)),
            config_path,
        };

        if !state.config_path.exists() {
            let _ = state.save();
        }

        state
    }

    /// Returns a cloned handle to the atomic ad-blocker flag for native request filters.
    pub fn adblock_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.adblock_enabled)
    }

    /// Returns whether the ad-blocker is currently enabled.
    pub fn is_adblock_enabled(&self) -> bool {
        self.adblock_enabled.load(Ordering::SeqCst)
    }

    /// Sets the ad-blocker state and persists it to `config.json`.
    pub fn set_adblock_enabled(&self, enabled: bool) -> Result<bool, String> {
        self.adblock_enabled.store(enabled, Ordering::SeqCst);
        self.save()?;
        Ok(enabled)
    }

    /// Atomically toggles the ad-blocker state, persists it to `config.json`, and returns the new value.
    pub fn toggle_adblock(&self) -> Result<bool, String> {
        let previous = self.adblock_enabled.fetch_xor(true, Ordering::SeqCst);
        let next = !previous;
        self.save()?;
        Ok(next)
    }

    /// Persists the current configuration as JSON inside `app_config_dir()`.
    pub fn save(&self) -> Result<(), String> {
        if let Some(parent) = self.config_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create config directory: {e}"))?;
        }

        let config = AppConfig {
            adblock_enabled: self.is_adblock_enabled(),
        };
        let json = serde_json::to_string_pretty(&config)
            .map_err(|e| format!("Failed to serialize config: {e}"))?;

        fs::write(&self.config_path, json).map_err(|e| format!("Failed to write config file: {e}"))
    }
}
