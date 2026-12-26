use std::fs;
use std::path::Path;

use chrono::Utc;
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};

use crate::models::{FeedItem, ModSettings, ProviderError};

const SETTINGS_KEY: &str = "mod_settings";
const LATEST_SCHEMA_VERSION: i32 = 1;

/// Thread-safe SQLite storage for settings, bookmarks, history, and item metadata cache.
pub struct LocalStorage {
    conn: Mutex<Connection>,
}

impl LocalStorage {
    /// Opens or creates a SQLite database at `db_path`, enabling WAL mode and running migrations.
    pub fn open(db_path: &Path) -> Result<Self, ProviderError> {
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(map_storage_err)?;
            }
        }
        let conn = Connection::open(db_path).map_err(map_storage_err)?;
        Self::init(conn)
    }

    /// Opens an isolated in-memory SQLite database (useful for tests and ephemeral sessions).
    pub fn open_in_memory() -> Result<Self, ProviderError> {
        let conn = Connection::open_in_memory().map_err(map_storage_err)?;
        Self::init(conn)
    }

    fn init(conn: Connection) -> Result<Self, ProviderError> {
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA foreign_keys=ON;
             PRAGMA busy_timeout=5000;",
        )
        .map_err(map_storage_err)?;

        run_migrations(&conn)?;

        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Loads persisted moderation settings, returning defaults if none have been saved yet.
    pub fn load_settings(&self) -> Result<ModSettings, ProviderError> {
        let conn = self.conn.lock();
        let json: Option<String> = conn
            .query_row(
                "SELECT value_json FROM settings WHERE key = ?1",
                params![SETTINGS_KEY],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_storage_err)?;

        match json {
            Some(raw) => serde_json::from_str(&raw).map_err(|e| ProviderError::Parse {
                message: format!("failed to parse stored ModSettings: {e}"),
            }),
            None => Ok(ModSettings::default()),
        }
    }

    /// Persists moderation settings as JSON.
    pub fn save_settings(&self, settings: &ModSettings) -> Result<(), ProviderError> {
        let raw = serde_json::to_string(settings).map_err(map_storage_err)?;
        let now = now_epoch_sec();
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO settings (key, value_json, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET
                 value_json = excluded.value_json,
                 updated_at = excluded.updated_at",
            params![SETTINGS_KEY, raw, now],
        )
        .map_err(map_storage_err)?;
        Ok(())
    }

    /// Toggles bookmark status for `item`. Returns `true` if bookmarked after the call.
    pub fn toggle_bookmark(&self, item: &FeedItem) -> Result<bool, ProviderError> {
        let conn = self.conn.lock();
        let exists: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM bookmarks WHERE item_id = ?1",
                params![item.id],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_storage_err)?;

        if exists.is_some() {
            conn.execute("DELETE FROM bookmarks WHERE item_id = ?1", params![item.id])
                .map_err(map_storage_err)?;
            Ok(false)
        } else {
            let mut stored = item.clone();
            stored.is_bookmarked = true;
            let raw = serde_json::to_string(&stored).map_err(map_storage_err)?;
            let now = now_epoch_sec();
            conn.execute(
                "INSERT INTO bookmarks (item_id, item_json, created_at)
                 VALUES (?1, ?2, ?3)",
                params![item.id, raw, now],
            )
            .map_err(map_storage_err)?;
            Ok(true)
        }
    }

    /// Returns all bookmarked items ordered from newest to oldest.
    pub fn get_bookmarks(&self) -> Result<Vec<FeedItem>, ProviderError> {
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare("SELECT item_json FROM bookmarks ORDER BY created_at DESC, rowid DESC")
            .map_err(map_storage_err)?;

        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(map_storage_err)?;

        let mut items = Vec::new();
        for row in rows {
            let raw = row.map_err(map_storage_err)?;
            let mut item: FeedItem =
                serde_json::from_str(&raw).map_err(|e| ProviderError::Parse {
                    message: format!("failed to parse bookmarked FeedItem: {e}"),
                })?;
            item.is_bookmarked = true;
            items.push(item);
        }
        Ok(items)
    }

    /// Checks whether an item with `item_id` is currently bookmarked.
    pub fn is_bookmarked(&self, item_id: &str) -> Result<bool, ProviderError> {
        let conn = self.conn.lock();
        let exists: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM bookmarks WHERE item_id = ?1",
                params![item_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_storage_err)?;
        Ok(exists.is_some())
    }

    /// Appends a watch history entry with duration watched in milliseconds.
    pub fn record_watch_history(
        &self,
        item_id: &str,
        watched_ms: u64,
    ) -> Result<(), ProviderError> {
        let now = now_epoch_sec();
        let watched_ms_i64 = i64::try_from(watched_ms).unwrap_or(i64::MAX);
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO watch_history (item_id, watched_ms, watched_at)
             VALUES (?1, ?2, ?3)",
            params![item_id, watched_ms_i64, now],
        )
        .map_err(map_storage_err)?;
        Ok(())
    }

    /// Returns up to `limit` recent watch history entries as `(item_id, watched_ms, watched_at)`.
    pub fn get_watch_history(
        &self,
        limit: usize,
    ) -> Result<Vec<(String, u64, i64)>, ProviderError> {
        let limit_i64 = i64::try_from(limit).unwrap_or(i64::MAX);
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare(
                "SELECT item_id, watched_ms, watched_at
                 FROM watch_history
                 ORDER BY watched_at DESC, id DESC
                 LIMIT ?1",
            )
            .map_err(map_storage_err)?;

        let rows = stmt
            .query_map(params![limit_i64], |row| {
                let item_id: String = row.get(0)?;
                let watched_ms: i64 = row.get(1)?;
                let watched_at: i64 = row.get(2)?;
                Ok((item_id, u64::try_from(watched_ms).unwrap_or(0), watched_at))
            })
            .map_err(map_storage_err)?;

        let mut result = Vec::new();
        for row in rows {
            result.push(row.map_err(map_storage_err)?);
        }
        Ok(result)
    }

    /// Records a search query (deduplicating and bumping its timestamp if already present).
    pub fn add_search_history(&self, query: &str) -> Result<(), ProviderError> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        let now = now_epoch_sec();
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO search_history (query, searched_at)
             VALUES (?1, ?2)
             ON CONFLICT(query) DO UPDATE SET searched_at = excluded.searched_at",
            params![trimmed, now],
        )
        .map_err(map_storage_err)?;
        Ok(())
    }

    /// Returns up to `limit` most recent search queries.
    pub fn get_search_history(&self, limit: usize) -> Result<Vec<String>, ProviderError> {
        let limit_i64 = i64::try_from(limit).unwrap_or(i64::MAX);
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare(
                "SELECT query
                 FROM search_history
                 ORDER BY searched_at DESC, id DESC
                 LIMIT ?1",
            )
            .map_err(map_storage_err)?;

        let rows = stmt
            .query_map(params![limit_i64], |row| row.get::<_, String>(0))
            .map_err(map_storage_err)?;

        let mut queries = Vec::new();
        for row in rows {
            queries.push(row.map_err(map_storage_err)?);
        }
        Ok(queries)
    }

    /// Clears all saved search queries.
    pub fn clear_search_history(&self) -> Result<(), ProviderError> {
        let conn = self.conn.lock();
        conn.execute("DELETE FROM search_history", [])
            .map_err(map_storage_err)?;
        Ok(())
    }

    /// Inserts or updates cached JSON metadata for a `FeedItem`.
    pub fn cache_item_metadata(&self, item: &FeedItem) -> Result<(), ProviderError> {
        let raw = serde_json::to_string(item).map_err(map_storage_err)?;
        let now = now_epoch_sec();
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO item_cache (item_id, item_json, cached_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(item_id) DO UPDATE SET
                 item_json = excluded.item_json,
                 cached_at = excluded.cached_at",
            params![item.id, raw, now],
        )
        .map_err(map_storage_err)?;
        Ok(())
    }

    /// Retrieves cached metadata for `item_id`, if present.
    pub fn get_cached_item(&self, item_id: &str) -> Result<Option<FeedItem>, ProviderError> {
        let conn = self.conn.lock();
        let json: Option<String> = conn
            .query_row(
                "SELECT item_json FROM item_cache WHERE item_id = ?1",
                params![item_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_storage_err)?;

        match json {
            Some(raw) => {
                let item = serde_json::from_str(&raw).map_err(|e| ProviderError::Parse {
                    message: format!("failed to parse cached FeedItem: {e}"),
                })?;
                Ok(Some(item))
            }
            None => Ok(None),
        }
    }
}

fn run_migrations(conn: &Connection) -> Result<(), ProviderError> {
    let version: i32 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(map_storage_err)?;

    if version < 1 {
        let sql = format!(
            "BEGIN IMMEDIATE;
             CREATE TABLE IF NOT EXISTS settings (
                 key TEXT PRIMARY KEY NOT NULL,
                 value_json TEXT NOT NULL,
                 updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS bookmarks (
                 item_id TEXT PRIMARY KEY NOT NULL,
                 item_json TEXT NOT NULL,
                 created_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS watch_history (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 item_id TEXT NOT NULL,
                 watched_ms INTEGER NOT NULL,
                 watched_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_watch_history_watched_at
                 ON watch_history(watched_at DESC, id DESC);
             CREATE TABLE IF NOT EXISTS search_history (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 query TEXT UNIQUE NOT NULL,
                 searched_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_search_history_searched_at
                 ON search_history(searched_at DESC, id DESC);
             CREATE TABLE IF NOT EXISTS item_cache (
                 item_id TEXT PRIMARY KEY NOT NULL,
                 item_json TEXT NOT NULL,
                 cached_at INTEGER NOT NULL
             );
             PRAGMA user_version = {LATEST_SCHEMA_VERSION};
             COMMIT;"
        );
        conn.execute_batch(&sql).map_err(map_storage_err)?;
    }

    Ok(())
}

fn now_epoch_sec() -> i64 {
    Utc::now().timestamp()
}

fn map_storage_err(err: impl std::fmt::Display) -> ProviderError {
    ProviderError::Storage {
        message: err.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Author, MediaKind, RegionConfig};

    fn dummy_item(id: &str) -> FeedItem {
        FeedItem {
            id: id.to_string(),
            kind: MediaKind::Video,
            description: format!("Item {id}"),
            created_at_epoch_sec: 1_700_000_000,
            author: Author {
                id: "auth-1".to_string(),
                unique_id: "tester".to_string(),
                nickname: "Tester".to_string(),
                avatar_url: "https://example.com/a.jpg".to_string(),
                bio: String::new(),
                verified: true,
                follower_count: 1000,
                following_count: 50,
                likes_count: 5000,
                video_count: 12,
                is_following: false,
            },
            video: None,
            carousel: Vec::new(),
            sound: None,
            like_count: 42,
            comment_count: 5,
            share_count: 3,
            bookmark_count: 2,
            play_count: 1000,
            is_liked: false,
            is_bookmarked: false,
            is_ad: false,
            is_sponsored: false,
            is_shop: false,
            is_live: false,
            hashtags: vec!["tikfast".to_string()],
        }
    }

    #[test]
    fn settings_roundtrip() {
        let storage = LocalStorage::open_in_memory().expect("in-memory db");
        assert_eq!(storage.load_settings().unwrap(), ModSettings::default());

        let updated = ModSettings {
            auto_scroll: true,
            default_speed: 1.5,
            cache_limit_mb: 512,
            blocked_keywords: vec!["promo".to_string()],
            region_config: RegionConfig {
                region: "KZ".to_string(),
                language: "ru-RU".to_string(),
                timezone: "Asia/Almaty".to_string(),
                proxy_url: Some("socks5h://127.0.0.1:1080".to_string()),
            },
            ..ModSettings::default()
        };

        storage.save_settings(&updated).unwrap();
        assert_eq!(storage.load_settings().unwrap(), updated);
    }

    #[test]
    fn bookmarks_toggle_and_list() {
        let storage = LocalStorage::open_in_memory().unwrap();
        let item1 = dummy_item("vid-1");
        let item2 = dummy_item("vid-2");

        assert!(!storage.is_bookmarked("vid-1").unwrap());
        assert!(storage.toggle_bookmark(&item1).unwrap());
        assert!(storage.is_bookmarked("vid-1").unwrap());
        assert!(storage.toggle_bookmark(&item2).unwrap());

        let list = storage.get_bookmarks().unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, "vid-2");
        assert!(list[0].is_bookmarked);

        assert!(!storage.toggle_bookmark(&item1).unwrap());
        assert!(!storage.is_bookmarked("vid-1").unwrap());
        assert_eq!(storage.get_bookmarks().unwrap().len(), 1);
    }

    #[test]
    fn watch_history_search_history_and_item_cache() {
        let storage = LocalStorage::open_in_memory().unwrap();
        storage.record_watch_history("vid-1", 4_500).unwrap();
        storage.record_watch_history("vid-2", 12_000).unwrap();
        let history = storage.get_watch_history(10).unwrap();
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].0, "vid-2");
        assert_eq!(history[0].1, 12_000);

        storage.add_search_history("rust").unwrap();
        storage.add_search_history("   ").unwrap();
        storage.add_search_history("android").unwrap();
        storage.add_search_history("rust").unwrap();
        let searches = storage.get_search_history(10).unwrap();
        assert_eq!(searches.len(), 2);
        assert!(searches.contains(&"rust".to_string()));
        assert!(searches.contains(&"android".to_string()));

        storage.clear_search_history().unwrap();
        assert!(storage.get_search_history(10).unwrap().is_empty());

        let item = dummy_item("cached-1");
        storage.cache_item_metadata(&item).unwrap();
        assert_eq!(storage.get_cached_item("cached-1").unwrap(), Some(item));
        assert_eq!(storage.get_cached_item("missing").unwrap(), None);
    }
}
