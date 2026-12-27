/// Generates the JavaScript initialization script injected into every child tab WebView.
/// Implements:
/// 1) Stream sniffer hooking `window.fetch`, `XMLHttpRequest.prototype.open`, DOM `<video>`, and `PerformanceObserver`
/// 2) Keyboard shortcut forwarding (Ctrl+T, Ctrl+W, Ctrl+Tab, F5)
/// 3) Top-frame SPA URL tracker & MCP page text snapshot reporter
/// 4) Dynamic Userscripts loaded from `~/.serna/scripts/*.js` (matched via `@match` headers)
pub fn build_init_script(tab_id: &str, bridge_token: &str) -> String {
    let template = r#"(function() {
  if (window.__SERNA_INJECTED__) return;
  window.__SERNA_INJECTED__ = true;

  const TAB_ID = "__SERNA_TAB_ID__";
  const BRIDGE_TOKEN = "__SERNA_BRIDGE_TOKEN__";
  const BRIDGE_URL = "http://127.0.0.1:10811";
  const MEDIA_RE = /(\.(m3u8|mpd|mp4|webm)(\?.*|#.*|$)|[?&](mime|format|type)=[^&]*(m3u8|mp4|mpegurl)|\/(master|index|playlist)\.m3u8)/i;
  const IGNORE_RE = /\.(jpg|jpeg|png|webp|gif|svg|css|js|woff2?|ico|ts|m4s|vtt)(\?.*|#.*|$)/i;
  const seenStreams = new Set();

  const rawFetch = window.fetch ? window.fetch.bind(window) : null;

  function postBridge(path, payload) {
    try {
      if (rawFetch) {
        const sep = path.indexOf("?") === -1 ? "?" : "&";
        rawFetch(BRIDGE_URL + path + sep + "token=" + encodeURIComponent(BRIDGE_TOKEN), {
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

  // 3. SPA URL change tracker (top-frame only, so iframes never overwrite tab URL)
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

        postBridge("/ipc/content", {
          tab_id: TAB_ID,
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
  }
})();"#;

    let mut core = template
        .replace("__SERNA_TAB_ID__", tab_id)
        .replace("__SERNA_BRIDGE_TOKEN__", bridge_token);
    let user_bundle = crate::userscripts::build_userscripts_bundle();
    if !user_bundle.is_empty() {
        core.push('\n');
        core.push_str(&user_bundle);
    }
    core
}
