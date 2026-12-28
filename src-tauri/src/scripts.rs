/// Generates the JavaScript initialization script injected into every child tab WebView.
/// Contains ZERO secret tokens. Uses WebView2's native host messaging channel
/// (`window.chrome.webview.postMessage`) so nothing appears in `performance.getEntriesByType('resource')`.
/// Implements:
/// 1) Stream sniffer hooking `window.fetch`, `XMLHttpRequest.prototype.open`, DOM `<video>`, and `PerformanceObserver`
/// 2) Keyboard shortcut forwarding (Ctrl+T, Ctrl+W, Ctrl+Tab, F5)
/// 3) Top-frame SPA URL tracker & event-driven page text snapshot reporter
/// 4) Dynamic Userscripts loaded from `~/.serna/scripts/*.js` (matched via `@match` headers)
pub fn build_init_script(adblock_enabled: bool) -> String {
    let adblock_flag = if adblock_enabled { "true" } else { "false" };
    let template = r#"(function() {
  if (window.__SERNA_INJECTED__) return;
  window.__SERNA_INJECTED__ = true;

  const MEDIA_RE = /(\.(m3u8|mpd|mp4|webm)(\?.*|#.*|$)|[?&](mime|format|type)=[^&]*(m3u8|mp4|mpegurl)|\/(master|index|playlist)\.m3u8)/i;
  const IGNORE_RE = /\.(jpg|jpeg|png|webp|gif|svg|css|js|woff2?|ico|ts|m4s|vtt)(\?.*|#.*|$)/i;
  const seenStreams = new Set();

  // Capture native postMessage and JSON.stringify at document-start before any page script runs.
  const nativePost = (window.chrome && window.chrome.webview && typeof window.chrome.webview.postMessage === "function")
    ? window.chrome.webview.postMessage.bind(window.chrome.webview)
    : null;
  const nativeStringify = JSON.stringify;

  function postHost(kind, data) {
    try {
      if (nativePost) {
        nativePost(nativeStringify({ __serna_msg: true, kind: kind, data: data }));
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

    postHost("stream", {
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

  // 2. Keyboard shortcuts forwarding (Ctrl+T, Ctrl+W, Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+H, F5)
  window.addEventListener("keydown", function(e) {
    const key = (e.key || "").toLowerCase();
    if (e.ctrlKey && !e.altKey && !e.shiftKey && key === "t") {
      e.preventDefault();
      e.stopPropagation();
      postHost("shortcut", { action: "new-tab" });
    } else if (e.ctrlKey && !e.altKey && !e.shiftKey && key === "w") {
      e.preventDefault();
      e.stopPropagation();
      postHost("shortcut", { action: "close-tab" });
    } else if (e.ctrlKey && !e.altKey && key === "tab") {
      e.preventDefault();
      e.stopPropagation();
      postHost("shortcut", { action: e.shiftKey ? "prev-tab" : "next-tab" });
    } else if (e.ctrlKey && !e.altKey && !e.shiftKey && key === "h") {
      e.preventDefault();
      e.stopPropagation();
      postHost("shortcut", { action: "toggle-history" });
    } else if (e.key === "F5") {
      e.preventDefault();
      e.stopPropagation();
      postHost("shortcut", { action: "reload" });
    }
  }, true);

  // 3. SPA URL change tracker (top-frame only, so iframes never overwrite tab URL)
  if (window === window.top) {
    let lastReportedUrl = window.location.href;
    function reportUrlIfChanged(force) {
      try {
        const cur = window.location.href;
        if (!cur || (!force && cur === lastReportedUrl)) return;
        lastReportedUrl = cur;
        postHost("url", {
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

  // 5. Event-driven page snapshot reporter for MCP & opt-in FTS5 history (top-frame only, no polling)
  if (window === window.top) {
    let lastSnapKey = "";
    let snapTimer = null;

    function reportSnapshot() {
      try {
        const hasPassword = !!document.querySelector('input[type="password"]');
        const rawText = (document.body && document.body.innerText)
          ? document.body.innerText.replace(/\s+/g, " ").trim().slice(0, 16000)
          : "";
        const curUrl = window.location.href || "";
        const snapKey = curUrl + "|" + rawText.length + "|" + rawText.slice(0, 64);
        if (snapKey === lastSnapKey) return;
        lastSnapKey = snapKey;

        postHost("content", {
          title: document.title || "",
          url: curUrl,
          text: rawText,
          has_password_field: hasPassword
        });
      } catch (_) {}
    }

    function scheduleSnapshot(delayMs) {
      if (snapTimer) clearTimeout(snapTimer);
      snapTimer = setTimeout(reportSnapshot, delayMs);
    }

    window.addEventListener("load", function() { scheduleSnapshot(1200); });
    window.addEventListener("popstate", function() { scheduleSnapshot(1200); });
    window.addEventListener("yt-navigate-finish", function() { scheduleSnapshot(1500); });
    const origPush2 = history.pushState;
    if (typeof origPush2 === "function") {
      history.pushState = function() {
        const res = origPush2.apply(this, arguments);
        scheduleSnapshot(1400);
        return res;
      };
    }

    // 6. Media playback & dirty form activity reporter (prevents tab hibernation data/audio loss)
    let lastPlaying = false;
    let lastDirty = false;
    let dirtyForm = false;

    function checkPlayingMedia() {
      try {
        const media = document.querySelectorAll("audio, video");
        for (let i = 0; i < media.length; i++) {
          const m = media[i];
          if (!m.paused && !m.ended && m.readyState > 2) return true;
        }
      } catch (_) {}
      return false;
    }

    function reportActivity(force) {
      const playing = checkPlayingMedia();
      if (!force && playing === lastPlaying && dirtyForm === lastDirty) return;
      lastPlaying = playing;
      lastDirty = dirtyForm;
      postHost("activity", {
        playing_media: playing,
        dirty_form: dirtyForm
      });
    }

    document.addEventListener("play", function() { reportActivity(false); }, true);
    document.addEventListener("pause", function() { reportActivity(false); }, true);
    document.addEventListener("ended", function() { reportActivity(false); }, true);
    document.addEventListener("input", function(e) {
      try {
        const t = e.target;
        if (!t) return;
        const tag = (t.tagName || "").toUpperCase();
        const isEditable = tag === "TEXTAREA" || tag === "INPUT" || !!t.isContentEditable;
        if (!isEditable) return;
        const val = typeof t.value === "string" ? t.value : (t.textContent || "");
        if (val.trim().length > 0) {
          dirtyForm = true;
          reportActivity(false);
        }
      } catch (_) {}
    }, true);
    document.addEventListener("submit", function() {
      dirtyForm = false;
      reportActivity(false);
    }, true);
  }
})();"#;

    let adblock_loaded = if adblock_enabled { "true" } else { "false" };
    let mut core = format!(
        "window.__SERNA_ADBLOCK_ENABLED__ = {};\nwindow.__SERNA_ADBLOCK_SCRIPTS_LOADED__ = {};\n{}",
        adblock_flag, adblock_loaded, template
    );
    let user_bundle = crate::userscripts::build_userscripts_bundle(adblock_enabled);
    if !user_bundle.is_empty() {
        core.push('\n');
        core.push_str(&user_bundle);
    }
    core
}
