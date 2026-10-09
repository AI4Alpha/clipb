use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::path::Path;

pub const DEFAULT_LIMIT: usize = 5_000;
pub const MAX_TEXT_BYTES: usize = 1024 * 1024;
const PAGE_SIZE: usize = 80;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub id: i64,
    pub preview: String,
    pub updated_at: i64,
    pub char_count: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPage {
    pub items: Vec<HistoryItem>,
    pub total: usize,
    pub has_more: bool,
}

#[derive(Debug)]
pub struct RecentItem {
    pub id: i64,
    pub preview: String,
}

pub struct Store {
    conn: Connection,
    pub limit: usize,
}

pub fn fingerprint(text: &str) -> String {
    blake3::hash(text.as_bytes()).to_hex().to_string()
}

impl Store {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open(path)?)
    }

    fn from_connection(conn: Connection) -> rusqlite::Result<Self> {
        conn.busy_timeout(std::time::Duration::from_secs(3))?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA secure_delete=ON;
             CREATE TABLE IF NOT EXISTS history (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 content TEXT NOT NULL,
                 digest TEXT NOT NULL UNIQUE,
                 created_at INTEGER NOT NULL,
                 updated_at INTEGER NOT NULL,
                 char_count INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS history_recent ON history(updated_at DESC, id DESC);
             CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             PRAGMA user_version=1;",
        )?;
        let mut store = Self {
            conn,
            limit: DEFAULT_LIMIT,
        };
        store.limit = store
            .setting("limit")?
            .and_then(|s| s.parse().ok())
            .filter(|n| [500, 1000, 5000, 10000].contains(n))
            .unwrap_or(DEFAULT_LIMIT);
        Ok(store)
    }

    pub fn setting(&self, key: &str) -> rusqlite::Result<Option<String>> {
        self.conn
            .query_row("SELECT value FROM settings WHERE key=?1", [key], |r| {
                r.get(0)
            })
            .optional()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> rusqlite::Result<()> {
        self.conn.execute("INSERT INTO settings (key,value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [key, value])?;
        Ok(())
    }

    pub fn record(&mut self, text: &str, now: i64) -> rusqlite::Result<bool> {
        if text.trim().is_empty() || text.len() > MAX_TEXT_BYTES {
            return Ok(false);
        }
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO history (content,digest,created_at,updated_at,char_count)
             VALUES (?1,?2,?3,?3,?4)
             ON CONFLICT(digest) DO UPDATE SET updated_at=excluded.updated_at",
            params![text, fingerprint(text), now, text.chars().count()],
        )?;
        tx.execute("DELETE FROM history WHERE id IN (SELECT id FROM history ORDER BY updated_at DESC,id DESC LIMIT -1 OFFSET ?1)", [self.limit])?;
        tx.commit()?;
        Ok(true)
    }

    pub fn count(&self) -> rusqlite::Result<usize> {
        self.conn
            .query_row("SELECT COUNT(*) FROM history", [], |r| r.get(0))
    }

    pub fn search(&self, query: &str, offset: usize) -> rusqlite::Result<HistoryPage> {
        // Escape LIKE metacharacters: searching for %, _ or a backslash is literal.
        let escaped = query
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let pattern = format!("%{escaped}%");
        let total = self.conn.query_row(
            "SELECT COUNT(*) FROM history WHERE content LIKE ?1 ESCAPE '\\'",
            [&pattern],
            |r| r.get(0),
        )?;
        let mut statement = self.conn.prepare(
            "SELECT id,substr(content,1,240),updated_at,char_count FROM history
             WHERE content LIKE ?1 ESCAPE '\\' ORDER BY updated_at DESC,id DESC LIMIT ?2 OFFSET ?3",
        )?;
        let items = statement
            .query_map(params![pattern, PAGE_SIZE, offset], |row| {
                Ok(HistoryItem {
                    id: row.get(0)?,
                    preview: row.get(1)?,
                    updated_at: row.get(2)?,
                    char_count: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let has_more = offset + items.len() < total;
        Ok(HistoryPage {
            items,
            total,
            has_more,
        })
    }

    pub fn content(&self, id: i64) -> rusqlite::Result<String> {
        self.conn
            .query_row("SELECT content FROM history WHERE id=?1", [id], |r| {
                r.get(0)
            })
    }

    /// The tray has its own 100-item query, independent of UI pagination (80).
    pub fn recent_for_tray(&self) -> rusqlite::Result<Vec<RecentItem>> {
        let mut statement = self.conn.prepare(
            "SELECT id,substr(content,1,160) FROM history ORDER BY updated_at DESC,id DESC LIMIT 100",
        )?;
        let items = statement
            .query_map([], |row| {
                Ok(RecentItem {
                    id: row.get(0)?,
                    preview: row.get(1)?,
                })
            })?
            .collect();
        items
    }

    pub fn touch(&self, id: i64, now: i64) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE history SET updated_at=?1 WHERE id=?2",
            params![now, id],
        )?;
        Ok(())
    }

    pub fn delete(&self, id: i64) -> rusqlite::Result<()> {
        self.conn.execute("DELETE FROM history WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn clear(&self) -> rusqlite::Result<()> {
        self.conn.execute("DELETE FROM history", [])?;
        self.conn
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    }

    pub fn set_limit(&mut self, limit: usize) -> rusqlite::Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("INSERT INTO settings (key,value) VALUES ('limit',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [limit.to_string()])?;
        tx.execute("DELETE FROM history WHERE id IN (SELECT id FROM history ORDER BY updated_at DESC,id DESC LIMIT -1 OFFSET ?1)", [limit])?;
        tx.commit()?;
        self.limit = limit;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        Store::from_connection(Connection::open_in_memory().unwrap()).unwrap()
    }

    #[test]
    fn deduplicates_and_moves_recopied_text_to_top_without_changing_content() {
        let mut db = store();
        db.record("  你好\n世界  ", 1).unwrap();
        db.record("other", 2).unwrap();
        db.record("  你好\n世界  ", 3).unwrap();
        let page = db.search("", 0).unwrap();
        assert_eq!(page.total, 2);
        assert_eq!(db.content(page.items[0].id).unwrap(), "  你好\n世界  ");
        assert_eq!(page.items[0].updated_at, 3);
    }

    #[test]
    fn searches_chinese_and_literal_sql_wildcards() {
        let mut db = store();
        for text in [
            "这是剪贴板历史",
            "100%",
            "a_b",
            "aXb",
            "C:\\Users",
            "SELECT 'quoted'",
        ] {
            db.record(text, 1).unwrap();
        }
        for query in ["剪贴", "%", "_", "\\", "'quoted'"] {
            assert_eq!(db.search(query, 0).unwrap().total, 1, "{query}");
        }
        assert_eq!(db.search("select", 0).unwrap().total, 1);
        assert_eq!(db.search("' OR 1=1 --", 0).unwrap().total, 0);
    }

    #[test]
    fn bounds_history_and_paginates_without_losing_items() {
        let mut db = store();
        db.limit = 100;
        for n in 0..110 {
            db.record(&format!("item {n}"), n).unwrap();
        }
        let first = db.search("", 0).unwrap();
        let second = db.search("", 80).unwrap();
        assert_eq!(first.total, 100);
        assert_eq!(first.items.len(), 80);
        assert!(first.has_more);
        assert_eq!(second.items.len(), 20);
        assert!(!second.has_more);
        assert_eq!(second.items.last().unwrap().preview, "item 10");
    }

    #[test]
    fn tray_returns_latest_100_and_tracks_recopy_delete_and_clear() {
        let mut db = store();
        for n in 0..120 {
            db.record(&format!("item {n}"), n).unwrap();
        }
        let recent = db.recent_for_tray().unwrap();
        assert_eq!(recent.len(), 100);
        assert_eq!(recent.first().unwrap().preview, "item 119");
        assert_eq!(recent.last().unwrap().preview, "item 20");
        let old_id = db.search("item 0", 0).unwrap().items[0].id;
        db.touch(old_id, 200).unwrap();
        assert_eq!(db.recent_for_tray().unwrap()[0].id, old_id);
        db.delete(old_id).unwrap();
        assert_eq!(db.recent_for_tray().unwrap()[0].preview, "item 119");
        db.clear().unwrap();
        assert!(db.recent_for_tray().unwrap().is_empty());
    }

    #[test]
    fn persists_settings_and_content_across_restarts() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.sqlite3");
        {
            let mut db = Store::open(&path).unwrap();
            db.record("persistent", 1).unwrap();
            db.set_limit(500).unwrap();
            db.set_setting("paused", "true").unwrap();
        }
        let db = Store::open(&path).unwrap();
        assert_eq!(db.count().unwrap(), 1);
        assert_eq!(db.limit, 500);
        assert_eq!(db.setting("paused").unwrap().as_deref(), Some("true"));
    }

    #[test]
    fn rejects_empty_or_oversized_text_and_deletes_history() {
        let mut db = store();
        assert!(!db.record(" \n\t", 1).unwrap());
        assert!(!db.record(&"x".repeat(MAX_TEXT_BYTES + 1), 1).unwrap());
        db.record("first", 1).unwrap();
        db.record("second", 2).unwrap();
        let id = db.search("first", 0).unwrap().items[0].id;
        db.delete(id).unwrap();
        assert_eq!(db.count().unwrap(), 1);
        db.clear().unwrap();
        assert_eq!(db.count().unwrap(), 0);
    }
}
