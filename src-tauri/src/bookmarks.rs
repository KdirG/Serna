use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::State;
use url::Url;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
    pub created_at: i64,
}

#[derive(Clone)]
pub struct BookmarkStore {
    inner: Arc<Mutex<Vec<Bookmark>>>,
    path: PathBuf,
}

impl Default for BookmarkStore {
    fn default() -> Self {
        Self::new()
    }
}

impl BookmarkStore {
    pub fn new() -> Self {
        Self::with_path(default_bookmarks_path())
    }

    pub fn with_path(path: PathBuf) -> Self {
        let loaded = std::fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Vec<Bookmark>>(&raw).ok())
            .unwrap_or_default();
        Self {
            inner: Arc::new(Mutex::new(loaded)),
            path,
        }
    }

    pub fn list(&self) -> Vec<Bookmark> {
        self.inner.lock().unwrap().clone()
    }

    pub fn toggle(&self, raw_url: &str, title: &str) -> Result<Vec<Bookmark>, String> {
        let parsed = Url::parse(raw_url.trim()).map_err(|_| "Invalid bookmark URL".to_string())?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err("Only http:// and https:// URLs can be bookmarked".to_string());
        }
        let clean_url = parsed.to_string();
        let clean_title = if title.trim().is_empty() {
            clean_url.clone()
        } else {
            title.trim().chars().take(180).collect()
        };

        let snapshot = {
            let mut guard = self.inner.lock().unwrap();
            if let Some(pos) = guard.iter().position(|b| b.url == clean_url) {
                guard.remove(pos);
            } else {
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                guard.insert(
                    0,
                    Bookmark {
                        url: clean_url,
                        title: clean_title,
                        created_at: now,
                    },
                );
            }
            guard.clone()
        };

        self.save(&snapshot);
        Ok(snapshot)
    }

    pub fn remove(&self, url: &str) -> Vec<Bookmark> {
        let snapshot = {
            let mut guard = self.inner.lock().unwrap();
            guard.retain(|b| b.url != url);
            guard.clone()
        };
        self.save(&snapshot);
        snapshot
    }

    fn save(&self, list: &[Bookmark]) {
        if let Some(parent) = self.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(list) {
            let tmp = self.path.with_extension("json.tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, &self.path);
            }
        }
    }
}

fn default_bookmarks_path() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("com.serna.browser").join("bookmarks.json")
}

#[tauri::command]
pub fn list_bookmarks(store: State<'_, BookmarkStore>) -> Vec<Bookmark> {
    store.list()
}

#[tauri::command]
pub fn toggle_bookmark(
    store: State<'_, BookmarkStore>,
    url: String,
    title: String,
) -> Result<Vec<Bookmark>, String> {
    store.toggle(&url, &title)
}

#[tauri::command]
pub fn remove_bookmark(store: State<'_, BookmarkStore>, url: String) -> Vec<Bookmark> {
    store.remove(&url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bookmark_toggle_and_persistence() {
        let p = std::env::temp_dir().join(format!("serna-bm-{}.json", uuid::Uuid::new_v4()));
        let store = BookmarkStore::with_path(p.clone());

        assert!(store.toggle("javascript:alert(1)", "bad").is_err());
        let list = store.toggle("https://example.com/docs", "Docs").unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].title, "Docs");

        let reloaded = BookmarkStore::with_path(p.clone());
        assert_eq!(reloaded.list().len(), 1);

        let after_toggle = reloaded.toggle("https://example.com/docs", "Docs").unwrap();
        assert!(after_toggle.is_empty());

        let _ = std::fs::remove_file(&p);
    }
}
