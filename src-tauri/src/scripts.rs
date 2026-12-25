/// Generates the JavaScript initialization script injected into every child tab WebView.
/// Implements:
/// 1) Stream sniffer hooking `window.fetch` and `XMLHttpRequest.prototype.open` for .m3u8 / .mpd / .mp4
/// 2) Keyboard shortcut forwarding (Ctrl+T, Ctrl+W, Ctrl+Tab, F5)
/// 3) Lightweight cosmetic YouTube ad-skipper active only when AdBlock is ON
/// 4) Page text snapshot reporter for MCP `get_active_tab_content`
pub fn build_init_script(tab_id: &str) -> String {
    let template = r#"(function() {
  if (window.__SERNA_INJECTED__) return;
  window.__SERNA_INJECTED__ = true;

  const TAB_ID = "__SERNA_TAB_ID__";
  const BRIDGE_URL = "http://127.0.0.1:10811";
  const CONTROL_URL = "http://127.0.0.1:10809";
  const MEDIA_RE = /(\.(m3u8|mpd|mp4|webm)(\?.*|#.*|$)|[?&](mime|format|type)=[^&]*(m3u8|mp4|mpegurl)|\/(master|index|playlist)\.m3u8)/i;
  const IGNORE_RE = /\.(jpg|jpeg|png|webp|gif|svg|css|js|woff2?|ico|ts|m4s|vtt)(\?.*|#.*|$)/i;
  const seenStreams = new Set();

  const rawFetch = window.fetch ? window.fetch.bind(window) : null;

  function postBridge(path, payload) {
    try {
      if (rawFetch) {
        rawFetch(BRIDGE_URL + path, {
          method: "POST",
          headers: { "Content-Type": "text/plain" },
          body: JSON.stringify(payload),
          keepalive: true,
          mode: "cors"
        }).catch(function() {});
      }
    } catch (_) {}
  }

  function reportStream(rawUrl, label) {
    if (!rawUrl || typeof rawUrl !== "string") return;
    if (rawUrl.startsWith("blob:") || rawUrl.startsWith("data:")) return;
    let absUrl = rawUrl;
    try {
      absUrl = new URL(rawUrl, window.location.href).href;
    } catch (_) {}
    if (IGNORE_RE.test(absUrl)) return;
    if (!MEDIA_RE.test(absUrl)) return;
    if (seenStreams.has(absUrl)) return;
    seenStreams.add(absUrl);

    const match = absUrl.match(/(m3u8|mpd|mp4|webm)/i);
    const kind = match ? match[1].toLowerCase() : "stream";

    postBridge("/ipc/stream", {
      tab_id: TAB_ID,
      url: absUrl,
      kind: kind,
      referer: window.location.href,
      cookie: document.cookie || "",
      page_title: label || document.title || ""
    });
  }

  // 1a. Hook window.fetch
  const origFetch = window.fetch;
  if (typeof origFetch === "function") {
    window.fetch = function(input, init) {
      try {
        const reqUrl = typeof input === "string" ? input : (input && input.url ? input.url : "");
        reportStream(reqUrl);
      } catch (_) {}
      return origFetch.apply(this, arguments);
    };
  }

  // 1b. Hook XMLHttpRequest.prototype.open
  const origXhrOpen = XMLHttpRequest.prototype.open;
  if (typeof origXhrOpen === "function") {
    XMLHttpRequest.prototype.open = function(method, url) {
      try {
        if (typeof url === "string") {
          reportStream(url);
        }
      } catch (_) {}
      return origXhrOpen.apply(this, arguments);
    };
  }

  // 1c. Multi-video DOM scanner + PerformanceObserver (never drops entries after 250-item buffer limit)
  try {
    if (window.performance && typeof window.performance.setResourceTimingBufferSize === "function") {
      window.performance.setResourceTimingBufferSize(2000);
    }
    if (typeof PerformanceObserver === "function") {
      const perfObs = new PerformanceObserver(function(list) {
        const entries = list.getEntries();
        for (let i = 0; i < entries.length; i++) {
          if (entries[i] && entries[i].name) reportStream(entries[i].name);
        }
      });
      perfObs.observe({ type: "resource", buffered: true });
    }
  } catch (_) {}

  function scanDomVideos() {
    try {
      const videos = document.querySelectorAll("video");
      videos.forEach(function(v, idx) {
        const label = (v.getAttribute("title") || v.getAttribute("aria-label") || document.title || "Video") +
          (videos.length > 1 ? " #" + (idx + 1) : "");
        if (v.currentSrc) reportStream(v.currentSrc, label);
        if (v.src) reportStream(v.src, label);
        v.querySelectorAll("source").forEach(function(s) {
          if (s.src) reportStream(s.src, label);
        });
      });

      if (window.performance && typeof window.performance.getEntriesByType === "function") {
        const entries = window.performance.getEntriesByType("resource");
        for (let i = 0; i < entries.length; i++) {
          const name = entries[i] && entries[i].name;
          if (name) reportStream(name);
        }
      }
    } catch (_) {}
  }

  window.addEventListener("DOMContentLoaded", function() {
    scanDomVideos();
    try {
      const obs = new MutationObserver(function() { scanDomVideos(); });
      obs.observe(document.documentElement || document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["src"] });
    } catch (_) {}
  });
  setInterval(scanDomVideos, 2000);

  // 2. Keyboard shortcuts forwarding (Ctrl+T, Ctrl+W, Ctrl+Tab, F5)
  window.addEventListener("keydown", function(e) {
    const key = (e.key || "").toLowerCase();
    if (e.ctrlKey && !e.altKey && !e.shiftKey && key === "t") {
      e.preventDefault();
      e.stopPropagation();
      postBridge("/ipc/shortcut", { action: "new-tab", tab_id: TAB_ID });
    } else if (e.ctrlKey && !e.altKey && !e.shiftKey && key === "w") {
      e.preventDefault();
      e.stopPropagation();
      postBridge("/ipc/shortcut", { action: "close-tab", tab_id: TAB_ID });
    } else if (e.ctrlKey && key === "tab") {
      e.preventDefault();
      e.stopPropagation();
      postBridge("/ipc/shortcut", { action: "next-tab", tab_id: TAB_ID });
    } else if (e.key === "F5") {
      e.preventDefault();
      e.stopPropagation();
      postBridge("/ipc/shortcut", { action: "reload", tab_id: TAB_ID });
    }
  }, true);

  // 3. Cosmetic YouTube Ad-Skipper (active only when AdBlock is ON)
  const isYouTube = /(^|\.)youtube\.com$/i.test(window.location.hostname);
  if (isYouTube) {
    let adblockOn = true;

    function syncAdblockStatus() {
      origFetch(CONTROL_URL + "/status", { mode: "cors" })
        .then(function(r) { return r.json(); })
        .then(function(data) { adblockOn = !!data.adblock_enabled; })
        .catch(function() {});
    }
    syncAdblockStatus();
    setInterval(syncAdblockStatus, 4000);

    function runYouTubeAdCleaner() {
      if (!adblockOn) return;
      try {
        const skipBtn = document.querySelector(
          ".ytp-ad-skip-button, .ytp-ad-skip-button-modern, .ytp-skip-ad-button, button.ytp-ad-skip-button-modern"
        );
        if (skipBtn) skipBtn.click();

        const adShowing = document.querySelector(".ad-showing, .ad-interrupting");
        const video = document.querySelector("video.html5-main-video");
        if (adShowing && video) {
          video.muted = true;
          if (isFinite(video.duration) && video.duration > 0) {
            video.currentTime = video.duration;
          }
        }

        const banners = document.querySelectorAll(
          "ytd-ad-slot-renderer, ytd-banner-promo-renderer, #player-ads, .ytp-ad-overlay-container, ytd-promoted-sparkles-web-renderer"
        );
        banners.forEach(function(el) {
          el.style.display = "none";
        });
      } catch (_) {}
    }
    setInterval(runYouTubeAdCleaner, 500);
  }

  // 3b. Hide DuckDuckGo self-promo browser install popups/banners
  const isDDG = /(^|\.)duckduckgo\.com$/i.test(window.location.hostname);
  if (isDDG) {
    const injectDdgCss = function() {
      if (document.getElementById("__serna_ddg_clean")) return;
      const st = document.createElement("style");
      st.id = "__serna_ddg_clean";
      st.textContent = [
        ".js-badge-link, .badge-link, .ddg-extension-hide, .atb-banner,",
        ".onboarding-ed, .js-onboarding-ed, .js-hl-button,",
        "[data-testid='browser-download-prompt'], [class*='DownloadPrompt'],",
        "[class*='BrowserPromo'], [class*='InstallPrompt'], .header--aside__msg,",
        ".feedback-prompt, .js-feedback-prompt { display: none !important; visibility: hidden !important; }"
      ].join(" ");
      (document.head || document.documentElement).appendChild(st);
    };
    injectDdgCss();
    window.addEventListener("DOMContentLoaded", injectDdgCss);
  }

  // 4. SPA URL change tracker (top-frame only, so iframes never overwrite tab URL)
  if (window === window.top) {
    let lastReportedUrl = window.location.href;
    function reportUrlIfChanged(force) {
      try {
        const cur = window.location.href;
        if (!cur || (!force && cur === lastReportedUrl)) return;
        lastReportedUrl = cur;
        postBridge("/ipc/url", {
          tab_id: TAB_ID,
          url: cur,
          title: document.title || ""
        });
      } catch (_) {}
    }

    const origPushState = history.pushState;
    if (typeof origPushState === "function") {
      history.pushState = function() {
        const res = origPushState.apply(this, arguments);
        setTimeout(function() { reportUrlIfChanged(false); }, 50);
        return res;
      };
    }
    const origReplaceState = history.replaceState;
    if (typeof origReplaceState === "function") {
      history.replaceState = function() {
        const res = origReplaceState.apply(this, arguments);
        setTimeout(function() { reportUrlIfChanged(false); }, 50);
        return res;
      };
    }
    // Report top-frame URL immediately on load so tab URL is always accurate
    reportUrlIfChanged(true);
    window.addEventListener("DOMContentLoaded", function() { reportUrlIfChanged(true); });
    window.addEventListener("popstate", function() { reportUrlIfChanged(false); });
    window.addEventListener("hashchange", function() { reportUrlIfChanged(false); });
    window.addEventListener("yt-navigate-finish", function() { reportUrlIfChanged(true); });
    setInterval(function() { reportUrlIfChanged(false); }, 1000);
  }

  // 5. Lightweight page snapshot reporter for MCP get_active_tab_content (top-frame only)
  if (window === window.top) {
    function reportSnapshot() {
      try {
        const text = (document.body && document.body.innerText)
          ? document.body.innerText.slice(0, 16000)
          : "";
        postBridge("/ipc/content", {
          tab_id: TAB_ID,
          title: document.title || "",
          url: window.location.href || "",
          text: text
        });
      } catch (_) {}
    }

    window.addEventListener("load", function() {
      setTimeout(reportSnapshot, 800);
    });
    setInterval(reportSnapshot, 8000);
  }
})();"#;

    template.replace("__SERNA_TAB_ID__", tab_id)
}
