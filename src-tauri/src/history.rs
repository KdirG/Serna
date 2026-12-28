use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use rand::RngCore;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use url::Url;

const VAULT_MAGIC: &[u8; 4] = b"SRNV";
const VAULT_VERSION: u8 = 1;
const MAX_HISTORY_RECORDS: usize = 5000;
const MAX_CONTENT_CHARS: usize = 16000;

/// Built-in sensitive domains matched strictly by exact host or subdomain suffix (never substring).
const SENSITIVE_HOST_DOMAINS: &[&str] = &[
    // Turkish & global banking / fintech
    "garantibbva.com.tr",
    "garanti.com.tr",
    "isbank.com.tr",
    "akbank.com",
    "yapikredi.com.tr",
    "ziraatbank.com.tr",
    "vakifbank.com.tr",
    "halkbank.com.tr",
    "qnbfinansbank.com",
    "qnb.com.tr",
    "denizbank.com",
    "enpara.com",
    "papara.com",
    "ing.com.tr",
    "teb.com.tr",
    "kuveytturk.com.tr",
    "albaraka.com.tr",
    "paypal.com",
    "stripe.com",
    "wise.com",
    "revolut.com",
    "binance.com",
    "coinbase.com",
    "btcturk.com",
    "paribu.com",
    // Government & health
    "turkiye.gov.tr",
    "enabiz.gov.tr",
    "mhrs.gov.tr",
    "gib.gov.tr",
    "sgk.gov.tr",
    "uyap.gov.tr",
    // Webmail & password managers
    "mail.google.com",
    "outlook.live.com",
    "outlook.office.com",
    "mail.yahoo.com",
    "proton.me",
    "protonmail.com",
    "bitwarden.com",
    "1password.com",
    "lastpass.com",
    "dashlane.com",
];

/// Sensitive URL path segments matched strictly by exact segment equality (e.g., `/auth` excludes
/// `/auth/callback` but does NOT exclude `/authors`).
const SENSITIVE_PATH_SEGMENTS: &[&str] = &[
    "login",
    "signin",
    "sign-in",
    "auth",
    "oauth",
    "oauth2",
    "sso",
    "checkout",
    "payment",
    "billing",
    "banking",
    "reset-password",
    "forgot-password",
    "2fa",
    "mfa",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistorySettings {
    /// Opt-in master toggle (disabled by default for privacy).
    pub enabled: bool,
    /// Opt-in toggle allowing local MCP clients to query history via `search_history`.
    pub mcp_access_enabled: bool,
    /// Automatically prune entries older than this many days.
    pub retention_days: u32,
    /// User-defined domains to never index.
    pub excluded_domains: Vec<String>,
}

impl Default for HistorySettings {
    fn default() -> Self {
        Self {
            enabled: false,
            mcp_access_enabled: false,
            retention_days: 30,
            excluded_domains: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryStatus {
    pub enabled: bool,
    pub mcp_access_enabled: bool,
    pub locked: bool,
    pub retention_days: u32,
    pub excluded_domains: Vec<String>,
    pub indexed_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryRecord {
    pub url: String,
    pub domain: String,
    pub title: String,
    pub content: String,
    pub content_hash: String,
    pub visited_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistorySearchHit {
    pub url: String,
    pub domain: String,
    pub title: String,
    pub snippet: String,
    pub visited_at: i64,
}

struct HistoryInner {
    settings: HistorySettings,
    conn: Option<Connection>,
    locked: bool,
    dirty: bool,
    base_dir: PathBuf,
}

#[derive(Clone)]
pub struct HistoryVault {
    inner: Arc<Mutex<HistoryInner>>,
}

impl Default for HistoryVault {
    fn default() -> Self {
        Self::new()
    }
}

impl HistoryVault {
    pub fn new() -> Self {
        Self::with_dir(default_vault_dir())
    }

    pub fn with_dir(base_dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&base_dir);
        let settings = load_settings(&base_dir).unwrap_or_default();
        let vault = Self {
            inner: Arc::new(Mutex::new(HistoryInner {
                settings: settings.clone(),
                conn: None,
                locked: !settings.enabled,
                dirty: false,
                base_dir,
            })),
        };
        if settings.enabled {
            if let Err(e) = vault.unlock() {
                eprintln!("[history] failed to unlock encrypted vault on startup: {}", e);
            }
        }
        vault
    }

    pub fn status(&self) -> HistoryStatus {
        let guard = self.inner.lock().unwrap();
        let indexed_count = guard
            .conn
            .as_ref()
            .and_then(|c| c.query_row("SELECT COUNT(*) FROM pages", [], |r| r.get::<_, i64>(0)).ok())
            .unwrap_or(0) as usize;
        HistoryStatus {
            enabled: guard.settings.enabled,
            mcp_access_enabled: guard.settings.mcp_access_enabled,
            locked: guard.locked || guard.conn.is_none(),
            retention_days: guard.settings.retention_days,
            excluded_domains: guard.settings.excluded_domains.clone(),
            indexed_count,
        }
    }

    pub fn set_enabled(&self, enabled: bool) -> Result<HistoryStatus, String> {
        {
            let mut guard = self.inner.lock().unwrap();
            guard.settings.enabled = enabled;
            save_settings(&guard.base_dir, &guard.settings)?;
        }
        if enabled {
            self.unlock()?;
        } else {
            self.lock()?;
        }
        Ok(self.status())
    }

    pub fn set_mcp_access(&self, allowed: bool) -> Result<HistoryStatus, String> {
        let mut guard = self.inner.lock().unwrap();
        guard.settings.mcp_access_enabled = allowed;
        save_settings(&guard.base_dir, &guard.settings)?;
        drop(guard);
        Ok(self.status())
    }

    pub fn add_excluded_domain(&self, raw_domain: &str) -> Result<HistoryStatus, String> {
        let domain = normalize_domain(raw_domain);
        if domain.is_empty() {
            return Ok(self.status());
        }
        let mut guard = self.inner.lock().unwrap();
        if !guard.settings.excluded_domains.iter().any(|d| d == &domain) {
            guard.settings.excluded_domains.push(domain.clone());
            save_settings(&guard.base_dir, &guard.settings)?;
        }
        // Also purge existing records matching this domain immediately
        if let Some(ref conn) = guard.conn {
            let pattern = format!("%.{}", domain);
            let _ = conn.execute(
                "DELETE FROM pages WHERE domain = ?1 OR domain LIKE ?2",
                params![domain, pattern],
            );
            guard.dirty = true;
        }
        drop(guard);
        let _ = self.flush_if_dirty();
        Ok(self.status())
    }

    pub fn remove_excluded_domain(&self, raw_domain: &str) -> Result<HistoryStatus, String> {
        let domain = normalize_domain(raw_domain);
        let mut guard = self.inner.lock().unwrap();
        guard.settings.excluded_domains.retain(|d| d != &domain);
        save_settings(&guard.base_dir, &guard.settings)?;
        drop(guard);
        Ok(self.status())
    }

    /// Unlocks the encrypted vault into an in-memory SQLite FTS5 database (zero plaintext on disk).
    pub fn unlock(&self) -> Result<HistoryStatus, String> {
        let base_dir = self.inner.lock().unwrap().base_dir.clone();
        let conn = open_memory_fts_db()?;
        let records = load_vault_records(&base_dir)?;

        let retention_days = self.inner.lock().unwrap().settings.retention_days;
        let cutoff = now_unix() - (retention_days as i64 * 86_400);

        {
            let tx = conn
                .unchecked_transaction()
                .map_err(|e| format!("sqlite tx error: {}", e))?;
            for rec in records {
                if rec.visited_at >= cutoff {
                    let _ = tx.execute(
                        "INSERT OR REPLACE INTO pages (url, domain, title, content, content_hash, visited_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                        params![
                            rec.url,
                            rec.domain,
                            rec.title,
                            rec.content,
                            rec.content_hash,
                            rec.visited_at
                        ],
                    );
                }
            }
            tx.commit().map_err(|e| format!("sqlite commit error: {}", e))?;
        }

        {
            let mut guard = self.inner.lock().unwrap();
            guard.conn = Some(conn);
            guard.locked = false;
            guard.dirty = false;
        }
        Ok(self.status())
    }

    /// Saves dirty changes to the encrypted vault file and drops the in-memory SQLite DB from RAM.
    /// If persisting to disk fails, returns an error and preserves the in-memory DB so no data is lost.
    pub fn lock(&self) -> Result<HistoryStatus, String> {
        self.flush_if_dirty()?;
        {
            let mut guard = self.inner.lock().unwrap();
            guard.conn = None; // Safe to drop RAM index only after disk persistence succeeded
            guard.locked = true;
            guard.dirty = false;
        }
        Ok(self.status())
    }

    /// Permanently wipes all indexed pages from RAM and deletes the encrypted vault file.
    pub fn clear_all(&self) -> Result<HistoryStatus, String> {
        let mut guard = self.inner.lock().unwrap();
        if let Some(ref conn) = guard.conn {
            let _ = conn.execute("DELETE FROM pages", []);
        }
        let vault_path = guard.base_dir.join("history.vault");
        if vault_path.exists() {
            let _ = std::fs::remove_file(&vault_path);
        }
        guard.dirty = false;
        drop(guard);
        Ok(self.status())
    }

    /// Returns true if `raw_url` matches built-in sensitive sites (banks, gov, webmail, auth paths)
    /// or any user-excluded domain. Used by both history indexing and MCP `get_active_tab_content`.
    pub fn is_sensitive_url(&self, raw_url: &str) -> bool {
        let guard = self.inner.lock().unwrap();
        check_and_extract_domain(raw_url, &guard.settings.excluded_domains).is_none()
    }

    /// Indexes a visited page snapshot if history is enabled, unlocked, and the URL passes privacy filters.
    pub fn record_page(&self, url: &str, title: &str, text: &str, has_password_field: bool) {
        if has_password_field {
            return;
        }
        let clean_text = text.trim();
        if clean_text.len() < 20 {
            return;
        }

        let mut guard = self.inner.lock().unwrap();
        if !guard.settings.enabled || guard.locked {
            return;
        }
        let Some(ref conn) = guard.conn else {
            return;
        };

        let Some(domain) = check_and_extract_domain(url, &guard.settings.excluded_domains) else {
            return;
        };

        let truncated: String = clean_text.chars().take(MAX_CONTENT_CHARS).collect();
        let content_hash = fast_hash(&truncated);
        let clean_title = if title.trim().is_empty() {
            url.to_string()
        } else {
            title.trim().to_string()
        };
        let now = now_unix();

        // Skip redundant FTS re-indexing if URL already has identical content hash
        let existing_hash: Option<String> = conn
            .query_row(
                "SELECT content_hash FROM pages WHERE url = ?1",
                params![url],
                |r| r.get(0),
            )
            .ok();

        if existing_hash.as_deref() == Some(content_hash.as_str()) {
            let _ = conn.execute(
                "UPDATE pages SET visited_at = ?1, title = ?2 WHERE url = ?3",
                params![now, clean_title, url],
            );
            guard.dirty = true;
            return;
        }

        let res = conn.execute(
            "INSERT INTO pages (url, domain, title, content, content_hash, visited_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(url) DO UPDATE SET
               domain = excluded.domain,
               title = excluded.title,
               content = excluded.content,
               content_hash = excluded.content_hash,
               visited_at = excluded.visited_at",
            params![url, domain, clean_title, truncated, content_hash, now],
        );

        if res.is_ok() {
            // Enforce max cap & retention
            let cutoff = now - (guard.settings.retention_days as i64 * 86_400);
            let _ = conn.execute("DELETE FROM pages WHERE visited_at < ?1", params![cutoff]);
            let _ = conn.execute(
                "DELETE FROM pages WHERE id NOT IN (SELECT id FROM pages ORDER BY visited_at DESC LIMIT ?1)",
                params![MAX_HISTORY_RECORDS as i64],
            );
            guard.dirty = true;
        }
    }

    /// Searches the in-memory FTS5 index (or returns recent pages when query is empty).
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<HistorySearchHit>, String> {
        let guard = self.inner.lock().unwrap();
        if !guard.settings.enabled {
            return Err("History indexing is disabled (opt-in)".to_string());
        }
        if guard.locked || guard.conn.is_none() {
            return Err("History vault is locked".to_string());
        }
        let conn = guard.conn.as_ref().unwrap();
        let lim = limit.clamp(1, 100) as i64;
        let trimmed = query.trim();

        if trimmed.is_empty() {
            let mut stmt = conn
                .prepare(
                    "SELECT url, domain, title, substr(content, 1, 180), visited_at
                     FROM pages ORDER BY visited_at DESC LIMIT ?1",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![lim], |r| {
                    Ok(HistorySearchHit {
                        url: r.get(0)?,
                        domain: r.get(1)?,
                        title: r.get(2)?,
                        snippet: r.get(3)?,
                        visited_at: r.get(4)?,
                    })
                })
                .map_err(|e| e.to_string())?;
            return Ok(rows.filter_map(Result::ok).collect());
        }

        let fts_query = sanitize_fts_query(trimmed);
        if fts_query.is_empty() {
            return Ok(Vec::new());
        }

        let mut stmt = conn
            .prepare(
                "SELECT p.url, p.domain, p.title,
                        snippet(pages_fts, 1, '«', '»', '…', 18),
                        p.visited_at
                 FROM pages_fts
                 JOIN pages p ON pages_fts.rowid = p.id
                 WHERE pages_fts MATCH ?1
                 ORDER BY bm25(pages_fts, 4.0, 1.0, 0.5), p.visited_at DESC
                 LIMIT ?2",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map(params![fts_query, lim], |r| {
                Ok(HistorySearchHit {
                    url: r.get(0)?,
                    domain: r.get(1)?,
                    title: r.get(2)?,
                    snippet: r.get(3)?,
                    visited_at: r.get(4)?,
                })
            })
            .map_err(|e| e.to_string())?;

        Ok(rows.filter_map(Result::ok).collect())
    }

    /// MCP-guarded search: requires enabled + unlocked + explicit `mcp_access_enabled`.
    pub fn search_for_mcp(&self, query: &str, limit: usize) -> Result<Vec<HistorySearchHit>, String> {
        {
            let guard = self.inner.lock().unwrap();
            if !guard.settings.enabled || !guard.settings.mcp_access_enabled {
                return Err("MCP history search is disabled by user settings".to_string());
            }
        }
        self.search(query, limit)
    }

    /// Encrypts and atomically persists the in-memory records to `history.vault` if modified.
    pub fn flush_if_dirty(&self) -> Result<(), String> {
        let (base_dir, records) = {
            let guard = self.inner.lock().unwrap();
            if !guard.dirty {
                return Ok(());
            }
            let Some(ref conn) = guard.conn else {
                return Ok(());
            };
            let mut stmt = conn
                .prepare(
                    "SELECT url, domain, title, content, content_hash, visited_at
                     FROM pages ORDER BY visited_at DESC LIMIT ?1",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![MAX_HISTORY_RECORDS as i64], |r| {
                    Ok(HistoryRecord {
                        url: r.get(0)?,
                        domain: r.get(1)?,
                        title: r.get(2)?,
                        content: r.get(3)?,
                        content_hash: r.get(4)?,
                        visited_at: r.get(5)?,
                    })
                })
                .map_err(|e| e.to_string())?;
            let recs: Vec<HistoryRecord> = rows.filter_map(Result::ok).collect();
            (guard.base_dir.clone(), recs)
        };

        save_vault_records(&base_dir, &records)?;
        self.inner.lock().unwrap().dirty = false;
        Ok(())
    }

    /// Spawns a lightweight background task that persists dirty vault changes every 2 minutes.
    pub fn start_auto_flush_task(&self) {
        let vault = self.clone();
        tauri::async_runtime::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(120));
            interval.tick().await; // skip immediate tick
            loop {
                interval.tick().await;
                if let Err(e) = vault.flush_if_dirty() {
                    eprintln!("[history] background vault flush error: {}", e);
                }
            }
        });
    }
}

fn open_memory_fts_db() -> Result<Connection, String> {
    let conn = Connection::open_in_memory().map_err(|e| format!("sqlite open error: {}", e))?;
    conn.execute_batch(
        "CREATE TABLE pages (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            url TEXT UNIQUE NOT NULL,
            domain TEXT NOT NULL,
            title TEXT NOT NULL,
            content TEXT NOT NULL,
            content_hash TEXT NOT NULL,
            visited_at INTEGER NOT NULL
        );
        CREATE VIRTUAL TABLE pages_fts USING fts5(
            title,
            content,
            url,
            content='pages',
            content_rowid='id',
            tokenize='unicode61 remove_diacritics 2'
        );
        CREATE TRIGGER pages_ai AFTER INSERT ON pages BEGIN
            INSERT INTO pages_fts(rowid, title, content, url)
            VALUES (new.id, new.title, new.content, new.url);
        END;
        CREATE TRIGGER pages_ad AFTER DELETE ON pages BEGIN
            INSERT INTO pages_fts(pages_fts, rowid, title, content, url)
            VALUES ('delete', old.id, old.title, old.content, old.url);
        END;
        CREATE TRIGGER pages_au AFTER UPDATE ON pages BEGIN
            INSERT INTO pages_fts(pages_fts, rowid, title, content, url)
            VALUES ('delete', old.id, old.title, old.content, old.url);
            INSERT INTO pages_fts(rowid, title, content, url)
            VALUES (new.id, new.title, new.content, new.url);
        END;",
    )
    .map_err(|e| format!("sqlite schema error: {}", e))?;
    Ok(conn)
}

/// Converts user search text into safe quoted FTS5 prefix tokens so punctuation never causes syntax errors.
fn sanitize_fts_query(raw: &str) -> String {
    let tokens: Vec<String> = raw
        .split_whitespace()
        .filter_map(|word| {
            let cleaned: String = word
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-' || *c == '.')
                .collect();
            if cleaned.is_empty() {
                None
            } else {
                let escaped = cleaned.replace('"', "");
                Some(format!("\"{}\"*", escaped))
            }
        })
        .collect();
    tokens.join(" AND ")
}

fn host_matches_domain(host: &str, domain: &str) -> bool {
    host == domain
        || (host.len() > domain.len()
            && host.ends_with(domain)
            && host.as_bytes()[host.len() - domain.len() - 1] == b'.')
}

fn is_local_or_private_host(host: &str) -> bool {
    if host.is_empty()
        || host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".lan")
        || host.ends_with(".internal")
    {
        return true;
    }

    let ip_str = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = ip_str.parse::<std::net::IpAddr>() {
        return match ip {
            std::net::IpAddr::V4(v4) => {
                let octets = v4.octets();
                let is_cgnat = octets[0] == 100 && (octets[1] & 0xC0) == 64; // 100.64.0.0/10
                v4.is_loopback()
                    || v4.is_private() // covers 10.0.0.0/8, 172.16.0.0/12 (172.16-31), 192.168.0.0/16
                    || v4.is_link_local() // 169.254.0.0/16
                    || v4.is_unspecified()
                    || is_cgnat
            }
            std::net::IpAddr::V6(v6) => {
                let seg0 = v6.segments()[0];
                let is_ula = (seg0 & 0xfe00) == 0xfc00; // fc00::/7
                let is_link_local = (seg0 & 0xffc0) == 0xfe80; // fe80::/10
                v6.is_loopback() || v6.is_unspecified() || is_ula || is_link_local
            }
        };
    }

    false
}

/// Returns `Some(domain)` if the URL is safe to index, or `None` if excluded by privacy rules.
pub fn check_and_extract_domain(raw_url: &str, user_excluded: &[String]) -> Option<String> {
    let parsed = Url::parse(raw_url).ok()?;
    let scheme = parsed.scheme();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let host = parsed.host_str()?.to_lowercase();
    if is_local_or_private_host(&host) {
        return None;
    }

    for domain in SENSITIVE_HOST_DOMAINS {
        if host_matches_domain(&host, domain) {
            return None;
        }
    }

    if let Some(segments) = parsed.path_segments() {
        for seg in segments {
            let seg_lower = seg.to_ascii_lowercase();
            if SENSITIVE_PATH_SEGMENTS.iter().any(|&s| s == seg_lower) {
                return None;
            }
        }
    }

    for ex in user_excluded {
        let ex_norm = normalize_domain(ex);
        if !ex_norm.is_empty() && host_matches_domain(&host, &ex_norm) {
            return None;
        }
    }

    Some(host)
}

fn normalize_domain(raw: &str) -> String {
    let trimmed = raw.trim().to_lowercase();
    if let Ok(u) = Url::parse(&trimmed) {
        if let Some(h) = u.host_str() {
            return h.trim_start_matches("www.").to_string();
        }
    }
    trimmed
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or("")
        .trim_start_matches("www.")
        .to_string()
}

fn fast_hash(s: &str) -> String {
    let mut hasher = DefaultHasher::new();
    s.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn default_vault_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("com.serna.browser")
}

fn load_settings(base_dir: &PathBuf) -> Option<HistorySettings> {
    let raw = std::fs::read_to_string(base_dir.join("history_settings.json")).ok()?;
    serde_json::from_str(&raw).ok()
}

fn save_settings(base_dir: &PathBuf, settings: &HistorySettings) -> Result<(), String> {
    let _ = std::fs::create_dir_all(base_dir);
    let data = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    std::fs::write(base_dir.join("history_settings.json"), data).map_err(|e| e.to_string())
}

// ============================================================================
// Vault Encryption: AES-256-GCM + Windows DPAPI Master Key Protection
// ============================================================================

fn load_or_create_master_key(base_dir: &PathBuf) -> Result<[u8; 32], String> {
    let key_path = base_dir.join("vault.key");
    if key_path.exists() {
        let protected = std::fs::read(&key_path).map_err(|e| format!("read vault.key: {}", e))?;
        let raw = dpapi_unprotect(&protected)?;
        if raw.len() == 32 {
            let mut key = [0u8; 32];
            key.copy_from_slice(&raw);
            return Ok(key);
        }
    }

    let mut key = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut key);
    let protected = dpapi_protect(&key)?;
    let _ = std::fs::create_dir_all(base_dir);
    std::fs::write(&key_path, protected).map_err(|e| format!("write vault.key: {}", e))?;
    Ok(key)
}

fn save_vault_records(base_dir: &PathBuf, records: &[HistoryRecord]) -> Result<(), String> {
    let key = load_or_create_master_key(base_dir)?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| format!("aes key error: {}", e))?;

    let plaintext = serde_json::to_vec(records).map_err(|e| e.to_string())?;
    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let ciphertext = cipher
        .encrypt(nonce, plaintext.as_ref())
        .map_err(|e| format!("vault encrypt error: {}", e))?;

    let mut blob = Vec::with_capacity(4 + 1 + 12 + ciphertext.len());
    blob.extend_from_slice(VAULT_MAGIC);
    blob.push(VAULT_VERSION);
    blob.extend_from_slice(&nonce_bytes);
    blob.extend_from_slice(&ciphertext);

    let vault_path = base_dir.join("history.vault");
    let tmp_path = base_dir.join("history.vault.tmp");
    std::fs::write(&tmp_path, blob).map_err(|e| format!("write vault tmp: {}", e))?;
    std::fs::rename(&tmp_path, &vault_path).map_err(|e| format!("rename vault: {}", e))?;
    Ok(())
}

fn load_vault_records(base_dir: &PathBuf) -> Result<Vec<HistoryRecord>, String> {
    let vault_path = base_dir.join("history.vault");
    if !vault_path.exists() {
        return Ok(Vec::new());
    }
    let blob = std::fs::read(&vault_path).map_err(|e| format!("read vault: {}", e))?;
    if blob.len() < 4 + 1 + 12 + 16 || &blob[0..4] != VAULT_MAGIC || blob[4] != VAULT_VERSION {
        return Err("invalid or unsupported history.vault header".to_string());
    }

    let key = load_or_create_master_key(base_dir)?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| format!("aes key error: {}", e))?;
    let nonce = Nonce::from_slice(&blob[5..17]);
    let ciphertext = &blob[17..];

    let plaintext = cipher
        .decrypt(nonce, ciphertext)
        .map_err(|_| "vault decryption failed (wrong user or corrupted file)".to_string())?;

    serde_json::from_slice(&plaintext).map_err(|e| format!("vault decode error: {}", e))
}

#[cfg(target_os = "windows")]
mod dpapi {
    use std::ptr;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut core::ffi::c_void,
            p_prompt_struct: *const core::ffi::c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut core::ffi::c_void,
            p_prompt_struct: *const core::ffi::c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(h_mem: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    }

    pub fn protect(data: &[u8]) -> Result<Vec<u8>, String> {
        let mut in_buf = data.to_vec();
        let in_blob = DataBlob {
            cb_data: in_buf.len() as u32,
            pb_data: in_buf.as_mut_ptr(),
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &in_blob,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 {
            return Err("Windows DPAPI CryptProtectData failed".to_string());
        }
        let slice = unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) };
        let result = slice.to_vec();
        unsafe {
            LocalFree(out_blob.pb_data as *mut core::ffi::c_void);
        }
        Ok(result)
    }

    pub fn unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
        let mut in_buf = data.to_vec();
        let in_blob = DataBlob {
            cb_data: in_buf.len() as u32,
            pb_data: in_buf.as_mut_ptr(),
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &in_blob,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 {
            return Err("Windows DPAPI CryptUnprotectData failed".to_string());
        }
        let slice = unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) };
        let result = slice.to_vec();
        unsafe {
            LocalFree(out_blob.pb_data as *mut core::ffi::c_void);
        }
        Ok(result)
    }
}

#[cfg(target_os = "windows")]
fn dpapi_protect(data: &[u8]) -> Result<Vec<u8>, String> {
    dpapi::protect(data)
}

#[cfg(target_os = "windows")]
fn dpapi_unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
    dpapi::unprotect(data)
}

#[cfg(not(target_os = "windows"))]
fn dpapi_protect(data: &[u8]) -> Result<Vec<u8>, String> {
    Ok(data.to_vec())
}

#[cfg(not(target_os = "windows"))]
fn dpapi_unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
    Ok(data.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_privacy_exclusions() {
        // Sensitive domains (exact + subdomain suffix)
        assert!(check_and_extract_domain("https://sub.garantibbva.com.tr/home", &[]).is_none());
        assert!(check_and_extract_domain("https://giris.turkiye.gov.tr/Giris/", &[]).is_none());
        // Unrelated domain merely containing "garanti" as a substring MUST NOT be falsely excluded
        assert_eq!(
            check_and_extract_domain("https://garantili-urunler.example.com/blog", &[]),
            Some("garantili-urunler.example.com".to_string())
        );

        // Path segment matching: `/login` and `/auth/callback` excluded, `/authors` allowed
        assert!(check_and_extract_domain("https://example.com/login", &[]).is_none());
        assert!(check_and_extract_domain("https://example.com/auth/callback", &[]).is_none());
        assert_eq!(
            check_and_extract_domain("https://example.com/authors/ada", &[]),
            Some("example.com".to_string())
        );

        // Private & local IP ranges including 172.16.0.0/12, 10.0.0.0/8, 192.168.0.0/16, link-local, IPv6 ULA
        assert!(check_and_extract_domain("http://127.0.0.1:8080/test", &[]).is_none());
        assert!(check_and_extract_domain("http://172.16.0.1/admin", &[]).is_none());
        assert!(check_and_extract_domain("http://172.31.255.10/dashboard", &[]).is_none());
        assert!(check_and_extract_domain("http://192.168.1.1/", &[]).is_none());
        assert!(check_and_extract_domain("http://10.0.0.5/", &[]).is_none());
        assert!(check_and_extract_domain("http://169.254.169.254/latest", &[]).is_none());
        assert!(check_and_extract_domain("http://[fc00::1]/", &[]).is_none());
        // Public IP outside 172.16-31 (e.g. 172.32.0.1) is allowed
        assert_eq!(
            check_and_extract_domain("http://172.32.0.1/docs", &[]),
            Some("172.32.0.1".to_string())
        );

        assert_eq!(
            check_and_extract_domain("https://doc.rust-lang.org/book/", &[]),
            Some("doc.rust-lang.org".to_string())
        );
        assert!(check_and_extract_domain(
            "https://private.example.org/docs",
            &["example.org".to_string()]
        )
        .is_none());
    }

    #[test]
    fn test_encrypted_fts5_roundtrip_and_lock() {
        let tmp_dir = std::env::temp_dir().join(format!("serna-vault-test-{}", uuid::Uuid::new_v4()));
        let vault = HistoryVault::with_dir(tmp_dir.clone());

        // Opt-in: disabled by default
        assert!(!vault.status().enabled);
        vault.record_page("https://rust-lang.org", "Rust", "Systems programming language", false);
        assert_eq!(vault.status().indexed_count, 0);

        // Enable & record
        vault.set_enabled(true).unwrap();
        vault.record_page(
            "https://rust-lang.org/learn",
            "Rust Öğrenme Rehberi",
            "Rust hızlı ve bellek güvenli bir sistem programlama dilidir. Türkçe karakter testi: şğüöçı.",
            false,
        );
        // Password field page must be ignored
        vault.record_page(
            "https://some-site.org/account",
            "Account",
            "Secret password page text that must never be indexed",
            true,
        );

        let hits = vault.search("güvenli", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].domain, "rust-lang.org");

        // Flush, lock, verify RAM cleared and disk file is encrypted (not plaintext)
        vault.lock().unwrap();
        assert!(vault.status().locked);
        assert!(vault.search("güvenli", 10).is_err());

        let raw_vault = std::fs::read(tmp_dir.join("history.vault")).unwrap();
        assert_eq!(&raw_vault[0..4], VAULT_MAGIC);
        let raw_str = String::from_utf8_lossy(&raw_vault);
        assert!(!raw_str.contains("rust-lang.org"));

        // Re-open from encrypted vault and verify FTS5 search works
        let vault2 = HistoryVault::with_dir(tmp_dir.clone());
        let hits2 = vault2.search("sistem", 10).unwrap();
        assert_eq!(hits2.len(), 1);
        assert_eq!(hits2[0].url, "https://rust-lang.org/learn");

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_lock_preserves_ram_on_flush_error() {
        let tmp_dir = std::env::temp_dir().join(format!("serna-vault-err-{}", uuid::Uuid::new_v4()));
        let vault = HistoryVault::with_dir(tmp_dir.clone());
        vault.set_enabled(true).unwrap();
        vault.record_page(
            "https://doc.rust-lang.org/std/",
            "Rust Std",
            "Important unsaved research notes in memory.",
            false,
        );

        // Force flush failure by replacing history.vault.tmp with a directory
        std::fs::create_dir_all(tmp_dir.join("history.vault.tmp")).unwrap();

        let lock_res = vault.lock();
        assert!(lock_res.is_err(), "lock must return Err when disk flush fails");
        assert!(!vault.status().locked, "vault must remain unlocked so RAM data is not lost");
        let hits = vault.search("unsaved", 10).unwrap();
        assert_eq!(hits.len(), 1);

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
