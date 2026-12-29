use std::path::{Path, PathBuf};

use serde::Serialize;

const DEFAULT_YOUTUBE_SCRIPT: &str = r#"// ==UserScript==
// @name         YouTube Ad Skipper
// @match        *://*.youtube.com/*
// @match        *://youtube.com/*
// @run-at       document-start
// @requires-adblock true
// ==/UserScript==

(function() {
  function runYouTubeAdCleaner() {
    try {
      if (window.__SERNA_ADBLOCK_ENABLED__ === false) return;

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
})();
"#;

/// Previous unmodified v1 YouTube default script (without `@requires-adblock` or flag check)
/// used to safely migrate existing installations without clobbering user-edited scripts.
const LEGACY_V1_YOUTUBE_SCRIPT: &str = r#"// ==UserScript==
// @name         YouTube Ad Skipper
// @match        *://*.youtube.com/*
// @match        *://youtube.com/*
// @run-at       document-start
// ==/UserScript==

(function() {
  function runYouTubeAdCleaner() {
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
})();
"#;

const DEFAULT_DDG_SCRIPT: &str = r#"// ==UserScript==
// @name         DuckDuckGo Promo Cleaner
// @match        *://*.duckduckgo.com/*
// @match        *://duckduckgo.com/*
// @run-at       document-start
// ==/UserScript==

(function() {
  function injectDdgCss() {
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
  }
  injectDdgCss();
  window.addEventListener("DOMContentLoaded", injectDdgCss);
})();
"#;

const DEFAULT_GOOGLE_SCRIPT: &str = r#"// ==UserScript==
// @name         Google Chrome Promo Blocker
// @match        *://*.google.com/*
// @match        *://google.com/*
// @match        *://*.google.com.tr/*
// @match        *://google.com.tr/*
// @run-at       document-start
// ==/UserScript==

(function() {
  function injectGoogleCss() {
    if (document.getElementById("__serna_google_clean")) return;
    const st = document.createElement("style");
    st.id = "__serna_google_clean";
    st.textContent = [
      'iframe[name="callout"],',
      'iframe[src*="ogs.google.com/widget/callout"],',
      'iframe[src*="/widget/callout"],',
      'div:has(> iframe[name="callout"]),',
      'div:has(> iframe[src*="widget/callout"]),',
      'div[role="dialog"]:has(iframe[name="callout"]),',
      'div[role="dialog"]:has(a[href*="google.com/chrome"]),',
      'div[role="dialog"]:has(a[href*="/chrome/"]),',
      'mobile-promo, #promos, .gb_Wd { display: none !important; visibility: hidden !important; pointer-events: none !important; }'
    ].join(" ");
    (document.head || document.documentElement).appendChild(st);
  }

  function removeCalloutNodes() {
    try {
      document.querySelectorAll('iframe[name="callout"], iframe[src*="widget/callout"]').forEach((iframe) => {
        const container = iframe.closest('div[role="dialog"], div[jsname], div[style*="position: fixed"], div[style*="position: absolute"]') || iframe.parentElement;
        if (container && container !== document.body && container !== document.documentElement) {
          container.remove();
        } else {
          iframe.remove();
        }
      });
    } catch (_) {}
  }

  injectGoogleCss();
  window.addEventListener("DOMContentLoaded", () => {
    injectGoogleCss();
    removeCalloutNodes();
  });

  const observer = new MutationObserver(() => {
    injectGoogleCss();
    removeCalloutNodes();
  });
  observer.observe(document.documentElement, { childList: true, subtree: true });
})();
"#;

#[derive(Debug, Clone, Serialize)]
pub struct UserscriptMeta {
    pub filename: String,
    pub name: String,
    pub matches: Vec<String>,
    pub enabled: bool,
    pub requires_adblock: bool,
    pub run_at: String,
    pub path: String,
}

#[derive(Debug, Clone)]
pub struct Userscript {
    pub meta: UserscriptMeta,
    pub code: String,
}

/// Returns `~/.serna/scripts` (using USERPROFILE on Windows, HOME on Unix).
pub fn scripts_dir() -> PathBuf {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    home.join(".serna").join("scripts")
}

/// Ensures `~/.serna/scripts/` exists, seeds default userscripts on first run,
/// and upgrades unmodified legacy `youtube-ad-skipper.user.js` copies (including old
/// versions that polled `127.0.0.1:10809/status` without auth) to the v2 host-synced version.
pub fn ensure_default_scripts() {
    let dir = scripts_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }

    let yt_path = dir.join("youtube-ad-skipper.user.js");
    if yt_path.exists() {
        if let Ok(existing) = std::fs::read_to_string(&yt_path) {
            if is_legacy_unmodified_youtube_script(&existing) {
                let _ = std::fs::write(&yt_path, DEFAULT_YOUTUBE_SCRIPT);
            }
        }
    }

    let marker = dir.join(".seeded");
    let marker_ver = std::fs::read_to_string(&marker).unwrap_or_default();
    if marker_ver.trim() == "v3" {
        return;
    }

    if !yt_path.exists() {
        let _ = std::fs::write(&yt_path, DEFAULT_YOUTUBE_SCRIPT);
    }

    let ddg_path = dir.join("duckduckgo-clean.user.js");
    if !ddg_path.exists() {
        let _ = std::fs::write(&ddg_path, DEFAULT_DDG_SCRIPT);
    }

    let google_path = dir.join("google-clean.user.js");
    if !google_path.exists() {
        let _ = std::fs::write(&google_path, DEFAULT_GOOGLE_SCRIPT);
    }

    let _ = std::fs::write(&marker, b"v3\n");
}

/// Detects unmodified legacy default YouTube Ad Skipper scripts so existing installs
/// are cleanly migrated without touching user-customized scripts.
pub fn is_legacy_unmodified_youtube_script(content: &str) -> bool {
    let norm = content.replace("\r\n", "\n");
    let v1_norm = LEGACY_V1_YOUTUBE_SCRIPT.replace("\r\n", "\n");
    if norm.trim() == v1_norm.trim() {
        return true;
    }
    // Earlier v0 default polled http://127.0.0.1:10809 (/status) directly from the page
    norm.contains("@name         YouTube Ad Skipper")
        && norm.contains("127.0.0.1:10809")
        && norm.contains("runYouTubeAdCleaner")
}

/// Loads all `*.js` userscripts from `~/.serna/scripts/` sorted by filename.
pub fn load_userscripts() -> Vec<Userscript> {
    let dir = scripts_dir();
    let Ok(read_dir) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };

    let mut paths: Vec<PathBuf> = read_dir
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|ext| ext.to_str())
                    .map(|ext| ext.eq_ignore_ascii_case("js"))
                    .unwrap_or(false)
        })
        .collect();

    paths.sort();

    paths
        .into_iter()
        .filter_map(|p| {
            let content = std::fs::read_to_string(&p).ok()?;
            Some(parse_userscript(&p, &content))
        })
        .collect()
}

pub fn list_userscript_meta() -> Vec<UserscriptMeta> {
    load_userscripts().into_iter().map(|u| u.meta).collect()
}

/// Parses `// ==UserScript==` metadata headers (`@name`, `@match`, `@include`, `@enabled`, `@run-at`).
pub fn parse_userscript(path: &Path, content: &str) -> Userscript {
    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("script.js")
        .to_string();

    let mut name = filename.clone();
    let mut matches: Vec<String> = Vec::new();
    let mut enabled = true;
    let mut requires_adblock = false;
    let mut run_at = "document-start".to_string();

    let mut in_header = false;
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.eq_ignore_ascii_case("// ==UserScript==") {
            in_header = true;
            continue;
        }
        if line.eq_ignore_ascii_case("// ==/UserScript==") {
            break;
        }
        if !in_header {
            continue;
        }
        let Some(rest) = line.strip_prefix("//") else {
            continue;
        };
        let rest = rest.trim();
        let mut parts = rest.splitn(2, char::is_whitespace);
        let key = parts.next().unwrap_or("").trim();
        let val = parts.next().unwrap_or("").trim();
        if val.is_empty() {
            continue;
        }

        match key.to_ascii_lowercase().as_str() {
            "@name" => name = val.to_string(),
            "@match" | "@include" => matches.push(val.to_string()),
            "@enabled" => {
                enabled = !matches!(val.to_ascii_lowercase().as_str(), "false" | "0" | "no" | "off");
            }
            "@requires-adblock" => {
                requires_adblock = matches!(
                    val.to_ascii_lowercase().as_str(),
                    "true" | "1" | "yes" | "on"
                );
            }
            "@run-at" => run_at = val.to_ascii_lowercase(),
            _ => {}
        }
    }

    if matches.is_empty() {
        matches.push("*://*/*".to_string());
    }

    Userscript {
        meta: UserscriptMeta {
            filename,
            name,
            matches,
            enabled,
            requires_adblock,
            run_at,
            path: path.to_string_lossy().to_string(),
        },
        code: content.to_string(),
    }
}

/// Converts a Tampermonkey/WebExtension `@match` pattern (e.g. `*://*.youtube.com/*`)
/// into a JavaScript RegExp pattern string.
pub fn match_pattern_to_regex(pattern: &str) -> String {
    let p = pattern.trim();
    if p == "<all_urls>" || p == "*" || p == "*://*/*" {
        return "^https?://.*$".to_string();
    }

    // Handle scheme://host/path patterns cleanly
    if let Some((scheme, rest)) = p.split_once("://") {
        let scheme_re = match scheme {
            "*" => "https?",
            other => other,
        };
        let (host, path) = match rest.find('/') {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, "/*"),
        };

        let host_re = if host == "*" {
            "[^/]+".to_string()
        } else if let Some(bare) = host.strip_prefix("*.") {
            format!("(?:[^/]+\\.)?{}", escape_regex_with_wildcard(bare))
        } else {
            escape_regex_with_wildcard(host)
        };

        let path_re = escape_regex_with_wildcard(path);
        return format!("^{}://{}{}$", scheme_re, host_re, path_re);
    }

    format!("^{}$", escape_regex_with_wildcard(p))
}

fn escape_regex_with_wildcard(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for ch in s.chars() {
        match ch {
            '*' => out.push_str(".*"),
            '.' | '+' | '?' | '^' | '$' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '\\' | '/' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

/// Compiles all enabled userscripts from `~/.serna/scripts/*.js` into a single
/// isolated JavaScript bundle guarded by each script's `@match` rules.
/// Scripts declaring `@requires-adblock true` are omitted completely when `adblock_enabled` is false.
pub fn build_userscripts_bundle(adblock_enabled: bool) -> String {
    let scripts = load_userscripts();
    compile_userscripts_bundle(&scripts, adblock_enabled)
}

/// Compiles ONLY enabled userscripts that declare `@requires-adblock true`
/// so Rust can dynamically inject them into already-open tabs when AdBlock is toggled ON.
pub fn build_adblock_only_userscripts_bundle() -> String {
    let scripts: Vec<Userscript> = load_userscripts()
        .into_iter()
        .filter(|s| s.meta.enabled && s.meta.requires_adblock)
        .collect();
    compile_userscripts_bundle(&scripts, true)
}

pub fn compile_userscripts_bundle(scripts: &[Userscript], adblock_enabled: bool) -> String {
    let mut bundle = String::new();

    for script in scripts {
        if !script.meta.enabled {
            continue;
        }
        if script.meta.requires_adblock && !adblock_enabled {
            continue;
        }
        let regex_literals: Vec<String> = script
            .meta
            .matches
            .iter()
            .map(|m| {
                let re = match_pattern_to_regex(m);
                let json_str = serde_json::to_string(&re).unwrap_or_else(|_| "\"^$\"".to_string());
                format!("new RegExp({}, \"i\")", json_str)
            })
            .collect();

        let name_json = serde_json::to_string(&script.meta.name)
            .unwrap_or_else(|_| "\"userscript\"".to_string());
        let defer_dom = matches!(
            script.meta.run_at.as_str(),
            "document-end" | "document-idle"
        );

        let wrapped_body = if defer_dom {
            format!(
                r#"function __run() {{
      try {{
{code}
      }} catch (e) {{
        console.error("[Serna Userscript]", {name}, e);
      }}
    }}
    if (document.readyState === "loading") {{
      window.addEventListener("DOMContentLoaded", __run, {{ once: true }});
    }} else {{
      __run();
    }}"#,
                code = script.code,
                name = name_json
            )
        } else {
            format!(
                r#"try {{
{code}
    }} catch (e) {{
      console.error("[Serna Userscript]", {name}, e);
    }}"#,
                code = script.code,
                name = name_json
            )
        };

        bundle.push_str(&format!(
            r#"
(function() {{
  try {{
    const __url = window.location.href || "";
    const __patterns = [{patterns}];
    if (!__patterns.some(function(re) {{ return re.test(__url); }})) return;
    {body}
  }} catch (_) {{}}
}})();
"#,
            patterns = regex_literals.join(", "),
            body = wrapped_body
        ));
    }

    bundle
}

#[tauri::command]
pub fn list_userscripts() -> Vec<UserscriptMeta> {
    list_userscript_meta()
}

#[tauri::command]
pub fn open_userscripts_folder() -> Result<(), String> {
    let dir = scripts_dir();
    let _ = std::fs::create_dir_all(&dir);
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer.exe")
            .arg(&dir)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_userscript_headers() {
        let src = r#"// ==UserScript==
// @name         My Custom Tweaks
// @match        *://*.youtube.com/*
// @match        https://example.com/watch*
// @run-at       document-end
// ==/UserScript==
console.log("hi");
"#;
        let parsed = parse_userscript(Path::new("tweaks.user.js"), src);
        assert_eq!(parsed.meta.name, "My Custom Tweaks");
        assert_eq!(parsed.meta.matches.len(), 2);
        assert!(parsed.meta.enabled);
        assert_eq!(parsed.meta.run_at, "document-end");
    }

    #[test]
    fn converts_match_patterns_to_regex() {
        let re = match_pattern_to_regex("*://*.youtube.com/*");
        assert_eq!(re, r"^https?://(?:[^/]+\.)?youtube\.com\/.*$");
        assert_eq!(match_pattern_to_regex("<all_urls>"), "^https?://.*$");
    }

    #[test]
    fn skips_adblock_userscripts_when_adblock_disabled() {
        let yt = parse_userscript(Path::new("youtube-ad-skipper.user.js"), DEFAULT_YOUTUBE_SCRIPT);
        assert!(yt.meta.requires_adblock);

        let bundle_on = compile_userscripts_bundle(&[yt.clone()], true);
        assert!(bundle_on.contains("runYouTubeAdCleaner"));

        let bundle_off = compile_userscripts_bundle(&[yt], false);
        assert!(!bundle_off.contains("runYouTubeAdCleaner"));
    }

    #[test]
    fn detects_legacy_youtube_scripts_for_safe_migration() {
        assert!(is_legacy_unmodified_youtube_script(LEGACY_V1_YOUTUBE_SCRIPT));
        let legacy_v0 = "// ==UserScript==\n// @name         YouTube Ad Skipper\n// ==/UserScript==\nfetch('http://127.0.0.1:10809/status'); function runYouTubeAdCleaner(){}";
        assert!(is_legacy_unmodified_youtube_script(legacy_v0));

        let custom = "// ==UserScript==\n// @name         My Custom YT Script\n// ==/UserScript==\nconsole.log('custom');";
        assert!(!is_legacy_unmodified_youtube_script(custom));
    }
}
