use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::WebviewWindow;
use url::Url;

const BLOCKED_HOST_SUFFIXES: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "adservice.google.com",
    "google-analytics.com",
    "googletagmanager.com",
    "imasdk.googleapis.com",
    "ads.youtube.com",
    "s0.2mdn.net",
];

const YOUTUBE_AD_PATH_PREFIXES: &[&str] = &[
    "/pagead/",
    "/api/stats/ads",
    "/ptracking",
    "/pcs/activeview",
    "/get_midroll_info",
    "/youtubei/v1/log_event",
];

fn host_matches(host: &str, domain: &str) -> bool {
    host == domain
        || (host.len() > domain.len()
            && host.ends_with(domain)
            && host.as_bytes()[host.len() - domain.len() - 1] == b'.')
}

/// Returns `true` when `raw_url` targets a known ad or ad-telemetry endpoint.
pub fn should_block_url(raw_url: &str) -> bool {
    let Ok(parsed) = Url::parse(raw_url) else {
        return false;
    };

    let Some(host_raw) = parsed.host_str() else {
        return false;
    };
    let host = host_raw.to_ascii_lowercase();

    // Never block actual media streams.
    if host_matches(&host, "googlevideo.com") {
        return false;
    }

    if BLOCKED_HOST_SUFFIXES
        .iter()
        .any(|domain| host_matches(&host, domain))
    {
        return true;
    }

    if host_matches(&host, "youtube.com") || host_matches(&host, "youtube-nocookie.com") {
        let path = parsed.path();
        if YOUTUBE_AD_PATH_PREFIXES
            .iter()
            .any(|prefix| path.starts_with(prefix))
        {
            return true;
        }

        // Legacy YouTube video ad/tracking endpoints.
        if path == "/get_video_info" {
            if let Some(query) = parsed.query() {
                if query.contains("adformat=") || query.contains("el=adunit") {
                    return true;
                }
            }
        }
    }

    false
}

/// Layer 1: Attaches native WebView2 request filtering on Windows.
#[cfg(target_os = "windows")]
pub fn attach_network_filter(
    window: &WebviewWindow,
    adblock_enabled: Arc<AtomicBool>,
) -> tauri::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2WebResourceRequestedEventArgs, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
    };
    use webview2_com::{take_pwstr, WebResourceRequestedEventHandler};
    use windows_core::{HSTRING, PWSTR};

    window.with_webview(move |webview| {
        let controller = webview.controller();
        let environment = webview.environment();

        let Ok(core) = (unsafe { controller.CoreWebView2() }) else {
            return;
        };

        let filter = HSTRING::from("*");
        if unsafe {
            core.AddWebResourceRequestedFilter(&filter, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)
        }
        .is_err()
        {
            return;
        }

        let handler = WebResourceRequestedEventHandler::create(Box::new(
            move |_sender, args: Option<ICoreWebView2WebResourceRequestedEventArgs>| {
                if !adblock_enabled.load(Ordering::Relaxed) {
                    return Ok(());
                }

                let Some(args) = args else {
                    return Ok(());
                };

                let request = unsafe { args.Request()? };
                let mut uri_ptr = PWSTR::null();
                unsafe { request.Uri(&mut uri_ptr)? };
                let uri = take_pwstr(uri_ptr);

                if should_block_url(&uri) {
                    let reason = HSTRING::from("Blocked");
                    let headers = HSTRING::from("Access-Control-Allow-Origin: *\r\n");
                    if let Ok(response) = unsafe {
                        environment.CreateWebResourceResponse(None, 403, &reason, &headers)
                    } {
                        let _ = unsafe { args.SetResponse(&response) };
                    }
                }

                Ok(())
            },
        ));

        let mut token = 0i64;
        let _ = unsafe { core.add_WebResourceRequested(&handler, &mut token) };
    })
}

/// Non-Windows stub keeping cross-platform builds clean.
#[cfg(not(target_os = "windows"))]
pub fn attach_network_filter(
    _window: &WebviewWindow,
    _adblock_enabled: Arc<AtomicBool>,
) -> tauri::Result<()> {
    Ok(())
}

/// Layer 2 + UI/Shortcut: Injected into `https://music.youtube.com` before page scripts run.
pub const INIT_SCRIPT: &str = r#"
(() => {
  if (window.top !== window.self) return;
  if (window.__YTM_ADBLOCK_INIT__) return;
  window.__YTM_ADBLOCK_INIT__ = true;

  const AD_KEYS = ['adPlacements', 'playerAds', 'adSlots'];

  let adblockEnabled = true;
  let stateResolved = false;

  const invokeTauri = (cmd, args) => {
    const invoke = window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke;
    if (typeof invoke !== 'function') return Promise.resolve(null);
    return invoke(cmd, args);
  };

  const statePromise = invokeTauri('get_adblock_state')
    .then((val) => {
      if (typeof val === 'boolean') {
        adblockEnabled = val;
      }
      stateResolved = true;
      return adblockEnabled;
    })
    .catch(() => {
      stateResolved = true;
      return adblockEnabled;
    });

  const isTargetEndpoint = (url) => {
    if (!url || typeof url !== 'string') return false;
    return (
      url.includes('/youtubei/v1/player') ||
      url.includes('/youtubei/v1/next') ||
      url.includes('/youtubei/v1/browse')
    );
  };

  const stripAdFields = (node) => {
    if (!node || typeof node !== 'object') return node;
    if (Array.isArray(node)) {
      for (let i = 0; i < node.length; i += 1) {
        stripAdFields(node[i]);
      }
      return node;
    }
    for (const key of AD_KEYS) {
      if (Object.prototype.hasOwnProperty.call(node, key)) {
        delete node[key];
      }
    }
    const keys = Object.keys(node);
    for (let i = 0; i < keys.length; i += 1) {
      const val = node[keys[i]];
      if (val && typeof val === 'object') {
        stripAdFields(val);
      }
    }
    return node;
  };

  const extractUrl = (input) => {
    if (typeof input === 'string') return input;
    if (input && typeof input.url === 'string') return input.url;
    return '';
  };

  // Wrap fetch: completely bypass interception when adblock is disabled.
  const origFetch = window.fetch.bind(window);
  window.fetch = async function (...args) {
    if (!stateResolved) {
      await statePromise;
    }
    if (!adblockEnabled) {
      return origFetch(...args);
    }

    const reqUrl = extractUrl(args[0]);
    const response = await origFetch(...args);
    if (!isTargetEndpoint(reqUrl)) {
      return response;
    }

    try {
      const clone = response.clone();
      const text = await clone.text();
      if (!text) return response;
      const data = JSON.parse(text);
      stripAdFields(data);

      const headers = new Headers(response.headers);
      headers.delete('content-length');
      return new Response(JSON.stringify(data), {
        status: response.status,
        statusText: response.statusText,
        headers,
      });
    } catch (_) {
      return response;
    }
  };

  // Wrap XMLHttpRequest: completely bypass interception when adblock is disabled.
  const OrigXHR = window.XMLHttpRequest;
  if (OrigXHR && OrigXHR.prototype) {
    const origOpen = OrigXHR.prototype.open;
    const origSend = OrigXHR.prototype.send;

    OrigXHR.prototype.open = function (method, url, ...rest) {
      this.__ytmUrl = typeof url === 'string' ? url : '';
      return origOpen.call(this, method, url, ...rest);
    };

    OrigXHR.prototype.send = function (...args) {
      if (!adblockEnabled || !isTargetEndpoint(this.__ytmUrl)) {
        return origSend.apply(this, args);
      }

      const self = this;
      let cachedCleanText = null;
      let cachedCleanJson = null;

      const cleanPayload = () => {
        if (cachedCleanText !== null) return cachedCleanText;
        try {
          const raw = Object.getOwnPropertyDescriptor(OrigXHR.prototype, 'responseText').get.call(self);
          if (!raw) return raw;
          const parsed = JSON.parse(raw);
          stripAdFields(parsed);
          cachedCleanJson = parsed;
          cachedCleanText = JSON.stringify(parsed);
          return cachedCleanText;
        } catch (_) {
          return null;
        }
      };

      const origTextDesc = Object.getOwnPropertyDescriptor(OrigXHR.prototype, 'responseText');
      const origRespDesc = Object.getOwnPropertyDescriptor(OrigXHR.prototype, 'response');

      if (origTextDesc && origTextDesc.get) {
        Object.defineProperty(self, 'responseText', {
          configurable: true,
          get() {
            if (!adblockEnabled) return origTextDesc.get.call(self);
            const cleaned = cleanPayload();
            return cleaned !== null ? cleaned : origTextDesc.get.call(self);
          },
        });
      }

      if (origRespDesc && origRespDesc.get) {
        Object.defineProperty(self, 'response', {
          configurable: true,
          get() {
            if (!adblockEnabled) return origRespDesc.get.call(self);
            if (self.responseType === 'json') {
              cleanPayload();
              return cachedCleanJson !== null ? cachedCleanJson : origRespDesc.get.call(self);
            }
            if (self.responseType === '' || self.responseType === 'text') {
              const cleaned = cleanPayload();
              return cleaned !== null ? cleaned : origRespDesc.get.call(self);
            }
            return origRespDesc.get.call(self);
          },
        });
      }

      return origSend.apply(this, args);
    };
  }

  const injectAdblockCss = () => {
    if (document.getElementById('ytm-adblock-style')) return;
    const style = document.createElement('style');
    style.id = 'ytm-adblock-style';
    style.textContent = `
      ytmusic-mealbar-promo-renderer,
      ytmusic-statement-banner-renderer,
      ytmusic-fullbleed-thumbnail-renderer[is-ad],
      ytd-ad-slot-renderer,
      ytd-display-ad-renderer,
      ytd-banner-promo-renderer,
      ytd-promoted-sparkles-web-renderer,
      ytm-promoted-sparkles-web-renderer,
      #masthead-ad,
      #player-ads,
      .ytp-ad-module,
      .ytp-ad-overlay-container,
      .ytp-ad-player-overlay,
      .ytp-ad-text-overlay {
        display: none !important;
      }
    `;
    (document.head || document.documentElement).appendChild(style);
  };

  const startAdSkipObserver = () => {
    const trySkip = () => {
      const player = document.querySelector('.html5-video-player');
      if (!player || !player.classList.contains('ad-showing')) return;
      const video = player.querySelector('video');
      if (video && isFinite(video.duration) && video.duration > 0) {
        video.muted = true;
        video.currentTime = video.duration;
      }
      const skipBtn = document.querySelector(
        '.ytp-ad-skip-button, .ytp-ad-skip-button-modern, .ytp-skip-ad-button'
      );
      if (skipBtn) skipBtn.click();
    };

    const observer = new MutationObserver(trySkip);
    observer.observe(document.documentElement, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ['class'],
    });
  };

  const ensureToggleStyles = () => {
    if (document.getElementById('ytm-adblock-toggle-style')) return;
    const style = document.createElement('style');
    style.id = 'ytm-adblock-toggle-style';
    style.textContent = `
      #ytm-adblock-toggle-btn {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        gap: 6px;
        height: 32px;
        padding: 0 10px;
        margin-right: 8px;
        border-radius: 16px;
        border: 1px solid rgba(255, 255, 255, 0.14);
        background: rgba(255, 255, 255, 0.06);
        color: #f1f1f1;
        font-family: Roboto, Arial, sans-serif;
        font-size: 12px;
        font-weight: 500;
        letter-spacing: 0.02em;
        cursor: pointer;
        user-select: none;
        transition: background-color 0.15s ease, border-color 0.15s ease, color 0.15s ease;
        flex-shrink: 0;
      }
      #ytm-adblock-toggle-btn:hover {
        background: rgba(255, 255, 255, 0.14);
        border-color: rgba(255, 255, 255, 0.28);
      }
      #ytm-adblock-toggle-btn[data-enabled="false"] {
        background: transparent;
        border-color: rgba(255, 255, 255, 0.08);
        color: #888888;
      }
      #ytm-adblock-toggle-btn[data-enabled="false"]:hover {
        background: rgba(255, 255, 255, 0.08);
        color: #c4c4c4;
      }
      #ytm-adblock-toggle-btn svg {
        width: 15px;
        height: 15px;
        display: block;
      }
    `;
    (document.head || document.documentElement).appendChild(style);
  };

  const shieldOnSvg =
    '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">' +
    '<path d="M12 2L4 5.5v6.09c0 5.05 3.41 9.76 8 10.91 4.59-1.15 8-5.86 8-10.91V5.5L12 2zm-1.2 13.6L7.4 12.2l1.4-1.4 2 2 4.6-4.6 1.4 1.4-6 6z"/>' +
    '</svg>';

  const shieldOffSvg =
    '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">' +
    '<path d="M4.27 3L3 4.27l2.58 2.58C5.2 7.01 4 7.54 4 7.54v4.05c0 5.05 3.41 9.76 8 10.91 2.02-.51 3.84-1.66 5.23-3.22L19.73 21 21 19.73 4.27 3zM12 2L6.68 4.33 19.2 16.85c.51-1.63.8-3.41.8-5.26V5.5L12 2z"/>' +
    '</svg>';

  const renderToggleButton = () => {
    ensureToggleStyles();
    const rightContent = document.querySelector('ytmusic-nav-bar .right-content');
    if (!rightContent) return;

    let btn = document.getElementById('ytm-adblock-toggle-btn');
    if (!btn) {
      btn = document.createElement('button');
      btn.id = 'ytm-adblock-toggle-btn';
      btn.type = 'button';
      btn.addEventListener('click', (e) => {
        e.preventDefault();
        e.stopPropagation();
        invokeTauri('toggle_adblock');
      });
      rightContent.insertBefore(btn, rightContent.firstChild);
    }

    btn.dataset.enabled = adblockEnabled ? 'true' : 'false';
    btn.setAttribute('aria-pressed', adblockEnabled ? 'true' : 'false');
    btn.title = `Ad-Blocker: ${adblockEnabled ? 'ON' : 'OFF'} (Ctrl+Shift+B)`;
    btn.innerHTML = `${adblockEnabled ? shieldOnSvg : shieldOffSvg}<span>${adblockEnabled ? 'AdBlock' : 'Ads On'}</span>`;
  };

  // Keyboard shortcut: Ctrl+Shift+B
  window.addEventListener(
    'keydown',
    (e) => {
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && !e.altKey && (e.code === 'KeyB' || (e.key && e.key.toLowerCase() === 'b'))) {
        e.preventDefault();
        e.stopPropagation();
        invokeTauri('toggle_adblock');
      }
    },
    true
  );

  const bootDomFeatures = async () => {
    await statePromise;

    if (adblockEnabled) {
      if (window.ytInitialPlayerResponse) {
        stripAdFields(window.ytInitialPlayerResponse);
      }
      injectAdblockCss();
      startAdSkipObserver();
    }

    renderToggleButton();
    const navObserver = new MutationObserver(() => {
      if (!document.getElementById('ytm-adblock-toggle-btn')) {
        renderToggleButton();
      }
    });
    if (document.body) {
      navObserver.observe(document.body, { childList: true, subtree: true });
    }
  };

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', bootDomFeatures, { once: true });
  } else {
    bootDomFeatures();
  }
})();
"#;

#[cfg(test)]
mod tests {
    use super::should_block_url;

    #[test]
    fn blocks_known_ad_hosts() {
        assert!(should_block_url(
            "https://googleads.g.doubleclick.net/pagead/id"
        ));
        assert!(should_block_url(
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js"
        ));
        assert!(should_block_url(
            "https://www.googleadservices.com/pagead/conversion.js"
        ));
        assert!(should_block_url(
            "https://imasdk.googleapis.com/js/sdkloader/ima3.js"
        ));
    }

    #[test]
    fn blocks_youtube_ad_telemetry_paths() {
        assert!(should_block_url(
            "https://music.youtube.com/pagead/conversion/?ai=123"
        ));
        assert!(should_block_url(
            "https://www.youtube.com/api/stats/ads?ns=yt"
        ));
        assert!(should_block_url(
            "https://music.youtube.com/ptracking?video_id=abc"
        ));
        assert!(should_block_url(
            "https://music.youtube.com/youtubei/v1/log_event?alt=json"
        ));
    }

    #[test]
    fn allows_music_and_media_streams() {
        assert!(!should_block_url("https://music.youtube.com/"));
        assert!(!should_block_url(
            "https://music.youtube.com/youtubei/v1/player?prettyPrint=false"
        ));
        assert!(!should_block_url(
            "https://rr3---sn-4g5e6nzz.googlevideo.com/videoplayback?id=1"
        ));
    }
}
