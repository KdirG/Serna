use std::path::{Path, PathBuf};

use serde::Serialize;

const DEFAULT_YOUTUBE_SCRIPT: &str = r#"// ==UserScript==
// @name         YouTube Ad Skipper
// @match        *://*.youtube.com/*
// @match        *://youtube.com/*
// @run-at       document-start
// ==/UserScript==

(function() {
  const CONTROL_URL = "http://127.0.0.1:10809";
  const rawFetch = window.fetch ? window.fetch.bind(window) : null;
  let adblockOn = true;

  function syncAdblockStatus() {
    if (!rawFetch) return;
    rawFetch(CONTROL_URL + "/status", { mode: "cors" })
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

#[derive(Debug, Clone, Serialize)]
pub struct UserscriptMeta {
    pub filename: String,
    pub name: String,
    pub matches: Vec<String>,
    pub enabled: bool,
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

/// Ensures `~/.serna/scripts/` exists and seeds default userscripts on first run.
pub fn ensure_default_scripts() {
    let dir = scripts_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }

    let marker = dir.join(".seeded");
    if marker.exists() {
        return;
    }

    let yt_path = dir.join("youtube-ad-skipper.user.js");
    if !yt_path.exists() {
        let _ = std::fs::write(&yt_path, DEFAULT_YOUTUBE_SCRIPT);
    }

    let ddg_path = dir.join("duckduckgo-clean.user.js");
    if !ddg_path.exists() {
        let _ = std::fs::write(&ddg_path, DEFAULT_DDG_SCRIPT);
    }

    let _ = std::fs::write(&marker, b"v1\n");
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
pub fn build_userscripts_bundle() -> String {
    let scripts = load_userscripts();
    let mut bundle = String::new();

    for script in scripts {
        if !script.meta.enabled {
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
}
