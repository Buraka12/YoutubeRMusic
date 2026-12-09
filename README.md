# YoutubeRMusic
!! Made With AI !!

A lightweight, native-feeling desktop wrapper for [YouTube Music](https://music.youtube.com) built with **Rust** and **Tauri v2**, featuring a toggleable dual-layer ad-blocker and zero Node.js/React frontend build overhead.

## Features

- **Native WebView2 Wrapper:** Loads `https://music.youtube.com` directly inside a Tauri v2 desktop window without bundling a heavy JS framework.
- **Dual-Layer Toggleable Ad-Blocker:**
  - **Layer 1 — Native Network Filtering (Windows WebView2):** Intercepts and blocks known ad and telemetry domains/paths at the WebView2 `WebResourceRequested` level when enabled, while leaving `googlevideo.com` media streams untouched.
  - **Layer 2 — Player API & DOM Cleaning:** Strips `adPlacements`, `playerAds`, and `adSlots` from YouTube Music `fetch`, `XMLHttpRequest`, and `ytInitialPlayerResponse` payloads, hides banner/promo ads with CSS, and skips residual ad overlays. When disabled, interception is cleanly bypassed.
- **Three Synchronized Toggle Controls:**
  1. **System Tray Checkmark:** `Ad-Blocker` toggle item alongside `Show / Hide` and `Quit`.
  2. **Monochrome Top-Bar Button:** Minimal button injected into the YouTube Music header matching the native dark theme.
  3. **Keyboard Shortcut:** `Ctrl+Shift+B`.
- **Persistent State:** Saves the ad-blocker toggle state to `config.json` in the OS application config directory and automatically reloads the webview when toggled so playback switches cleanly between ad-blocked and standard modes.

## Project Structure

```text
.
├── src-tauri/
│   ├── capabilities/
│   │   └── default.json    # Tauri v2 remote origin ACL for music.youtube.com
│   ├── icons/              # Application icons (PNG & ICO)
│   ├── src/
│   │   ├── main.rs         # Minimal binary entrypoint
│   │   ├── lib.rs          # App setup, window creation, IPC commands
│   │   ├── state.rs        # Thread-safe AppState & config.json persistence
│   │   ├── adblock.rs      # WebView2 request filter + injected JS/CSS module
│   │   └── tray.rs         # System tray icon & CheckMenuItem synchronization
│   ├── build.rs            # Tauri build script
│   ├── Cargo.toml          # Rust dependencies & Windows PE metadata
│   └── tauri.conf.json     # Tauri v2 configuration & bundle settings
└── README.md
```

## Prerequisites

- [Rust](https://www.rust-lang.org/tools/install) (stable MSVC toolchain on Windows)
- **Windows:** Microsoft Edge WebView2 Runtime (pre-installed on Windows 10/11) and Visual Studio C++ Build Tools + Windows SDK
- **Tauri CLI v2** (for building installers):
  ```powershell
  cargo install tauri-cli --version "^2" --locked
  ```

## Development & Building

Run in development mode:
```powershell
cd src-tauri
cargo run
```

Run checks and unit tests:
```powershell
cd src-tauri
cargo check --all-targets
cargo test
```

Build the release executable and Windows NSIS installer (`setup.exe`):
```powershell
cd src-tauri
cargo tauri build --bundles nsis
```

The installer is generated at:
`src-tauri/target/release/bundle/nsis/YoutubeRMusic_0.1.0_x64-setup.exe`

## Author

- **Publisher / Author:** Made with Antigravity Orchestrator Gemini4 Neon High

## Disclaimer

This project is an unofficial desktop wrapper for YouTube Music and is not affiliated with, endorsed by, or associated with Google LLC or YouTube.
