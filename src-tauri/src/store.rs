use crate::clipboard::{Format, StoredImage};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::path::{Path, PathBuf};

pub const DEFAULT_LIMIT: usize = 5_000;
pub const MAX_TEXT_BYTES: usize = 1024 * 1024;
/// `limit` value that keeps everything.
pub const UNLIMITED: usize = 0;
pub const MAX_LIMIT: usize = 1_000_000;
const PAGE_SIZE: usize = 80;
/// Stored in front of an image's size so that it can be found in either language. The
/// interface receives only the size.
const IMAGE_WORDS: &str = "图片 Image ";
/// Larger documents are listed as plain text to keep scrolling smooth.
const MAX_PREVIEW_HTML: usize = 200 * 1024;

/// A saved item with everything needed to put it back on the clipboard.
#[derive(Debug, PartialEq)]
pub enum Entry {
    Text(String, Format),
    Files(Vec<String>),
    Image(Vec<u8>),
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub id: i64,
    /// "text", "files" or "image".
    pub kind: String,
    pub preview: String,
    /// The preview can be shown with its formatting.
    pub rich: bool,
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

pub struct Store {
    conn: Connection,
    path: Option<PathBuf>,
    pub limit: usize,
}

pub fn fingerprint(text: &str) -> String {
    blake3::hash(text.as_bytes()).to_hex().to_string()
}

impl Entry {
    pub fn fingerprint(&self) -> String {
        match self {
            // Formatting is ignored: the same words are one entry.
            Self::Text(text, _) => fingerprint(text),
            Self::Files(paths) => format!("files:{}", fingerprint(&paths.join("\n"))),
            Self::Image(png) => format!("image:{}", blake3::hash(png).to_hex()),
        }
    }
}

/// One name per line; the interface joins them for the current language.
fn file_names(paths: &str) -> String {
    paths
        .lines()
        .map(|path| {
            path.trim_end_matches(['/', '\\'])
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or(path)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn prune(conn: &Connection, limit: usize) -> rusqlite::Result<()> {
    if limit != UNLIMITED {
        conn.execute("DELETE FROM history WHERE id IN (SELECT id FROM history ORDER BY updated_at DESC,id DESC LIMIT -1 OFFSET ?1)", [limit])?;
    }
    Ok(())
}

impl Store {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let mut store = Self::from_connection(Connection::open(path)?)?;
        store.path = Some(path.into());
        Ok(store)
    }

    fn from_connection(conn: Connection) -> rusqlite::Result<Self> {
        conn.busy_timeout(std::time::Duration::from_secs(3))?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA secure_delete=ON;
             PRAGMA journal_size_limit=4194304;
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
             PRAGMA user_version=3;",
        )?;
        // Checked by column rather than version, so switching between app versions is safe.
        // The large column goes last: SQLite reads through everything stored before a value.
        if conn.prepare("SELECT data FROM history LIMIT 0").is_err() {
            conn.execute_batch(
                "BEGIN;
                 ALTER TABLE history ADD COLUMN kind TEXT NOT NULL DEFAULT 'text';
                 ALTER TABLE history ADD COLUMN thumbnail BLOB;
                 ALTER TABLE history ADD COLUMN data BLOB;
                 COMMIT;",
            )?;
        }
        if conn.prepare("SELECT rtf FROM history LIMIT 0").is_err() {
            conn.execute_batch(
                "BEGIN;
                 ALTER TABLE history ADD COLUMN html BLOB;
                 ALTER TABLE history ADD COLUMN rtf BLOB;
                 COMMIT;",
            )?;
        }
        // Images were labelled in Chinese only at first.
        conn.execute(
            "UPDATE history SET content=replace(content,'图片 ',?1)
             WHERE kind='image' AND content NOT LIKE ?1||'%'",
            [IMAGE_WORDS],
        )?;
        // Lets image sizes be summed without visiting every text entry.
        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS history_images ON history(id) WHERE kind='image';",
        )?;
        // Incremental mode returns exactly the freed pages, so deleting stays fast however
        // large the history is. Switching an existing database takes one full rewrite.
        if conn.query_row("PRAGMA auto_vacuum", [], |r| r.get::<_, i64>(0))? != 2 {
            conn.execute_batch("PRAGMA auto_vacuum=INCREMENTAL; VACUUM;")?;
        }
        let mut store = Self {
            conn,
            path: None,
            limit: DEFAULT_LIMIT,
        };
        store.limit = store
            .setting("limit")?
            .and_then(|s| s.parse().ok())
            .filter(|n| *n <= MAX_LIMIT)
            .unwrap_or(DEFAULT_LIMIT);
        store.release_space();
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

    pub fn record_text(&mut self, text: &str, format: Format, now: i64) -> rusqlite::Result<bool> {
        if text.trim().is_empty() || text.len() > MAX_TEXT_BYTES {
            return Ok(false);
        }
        let entry = Entry::Text(text.into(), format);
        self.insert("text", text, &entry, text.chars().count(), None, now)
    }

    pub fn record_files(&mut self, paths: Vec<String>, now: i64) -> rusqlite::Result<bool> {
        let content = paths.join("\n");
        if content.is_empty() || content.len() > MAX_TEXT_BYTES {
            return Ok(false);
        }
        let count = paths.len();
        self.insert("files", &content, &Entry::Files(paths), count, None, now)
    }

    pub fn record_image(&mut self, image: StoredImage, now: i64) -> rusqlite::Result<bool> {
        let label = format!("{IMAGE_WORDS}{}×{}", image.width, image.height);
        let thumbnail = Some(image.thumbnail.as_slice());
        self.insert("image", &label, &Entry::Image(image.png), 0, thumbnail, now)
    }

    fn insert(
        &mut self,
        kind: &str,
        content: &str,
        entry: &Entry,
        count: usize,
        thumbnail: Option<&[u8]>,
        now: i64,
    ) -> rusqlite::Result<bool> {
        let (data, html, rtf) = match entry {
            Entry::Image(png) => (Some(png), None, None),
            Entry::Text(_, format) => (None, format.html.as_ref(), format.rtf.as_ref()),
            Entry::Files(_) => (None, None, None),
        };
        let limit = self.limit;
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO history (content,digest,created_at,updated_at,char_count,kind,thumbnail,data,html,rtf)
             VALUES (?1,?2,?3,?3,?4,?5,?6,?7,?8,?9)
             ON CONFLICT(digest) DO UPDATE SET
                 updated_at=excluded.updated_at, html=excluded.html, rtf=excluded.rtf",
            params![content, entry.fingerprint(), now, count, kind, thumbnail, data, html, rtf],
        )?;
        prune(&tx, limit)?;
        tx.commit()?;
        self.release_space();
        Ok(true)
    }

    /// Bytes the history takes on disk, including SQLite's write-ahead log.
    pub fn disk_bytes(&self) -> u64 {
        let Some(path) = &self.path else {
            return 0;
        };
        let mut wal = path.clone().into_os_string();
        wal.push("-wal");
        [path.clone(), wal.into()]
            .iter()
            .filter_map(|file| std::fs::metadata(file).ok())
            .map(|file| file.len())
            .sum()
    }

    pub fn image_bytes(&self) -> rusqlite::Result<u64> {
        self.conn.query_row(
            "SELECT COALESCE(SUM(length(data)+length(thumbnail)),0) FROM history WHERE kind='image'",
            [],
            |r| r.get::<_, i64>(0).map(|bytes| bytes as u64),
        )
    }

    /// Shrinks the files to what the history needs. The change itself is already saved, so a
    /// failure here only means the space is returned after the next change.
    fn release_space(&self) {
        for pragma in ["incremental_vacuum", "wal_checkpoint(TRUNCATE)"] {
            // Both do their work while the rows are being stepped through.
            let _ = self
                .conn
                .prepare(&format!("PRAGMA {pragma}"))
                .and_then(|mut statement| {
                    let mut rows = statement.query([])?;
                    while rows.next()?.is_some() {}
                    Ok(())
                });
        }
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
            "SELECT id,substr(content,1,CASE kind WHEN 'files' THEN 4096 ELSE 240 END),updated_at,char_count,kind,
                    html IS NOT NULL AND length(html)<=?4 FROM history
             WHERE content LIKE ?1 ESCAPE '\\' ORDER BY updated_at DESC,id DESC LIMIT ?2 OFFSET ?3",
        )?;
        let items = statement
            .query_map(
                params![pattern, PAGE_SIZE, offset, MAX_PREVIEW_HTML],
                |row| {
                    let kind: String = row.get(4)?;
                    let mut preview: String = row.get(1)?;
                    if kind == "files" {
                        preview = file_names(&preview).chars().take(240).collect();
                    } else if kind == "image" {
                        preview = preview.trim_start_matches(IMAGE_WORDS).to_string();
                    }
                    Ok(HistoryItem {
                        id: row.get(0)?,
                        kind,
                        preview,
                        rich: row.get(5)?,
                        updated_at: row.get(2)?,
                        char_count: row.get(3)?,
                    })
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let has_more = offset + items.len() < total;
        Ok(HistoryPage {
            items,
            total,
            has_more,
        })
    }

    pub fn entry(&self, id: i64) -> rusqlite::Result<Entry> {
        self.conn.query_row(
            "SELECT kind,content,data,html,rtf FROM history WHERE id=?1",
            [id],
            |row| {
                Ok(match row.get::<_, String>(0)?.as_str() {
                    "image" => Entry::Image(row.get(2)?),
                    "files" => {
                        Entry::Files(row.get::<_, String>(1)?.lines().map(Into::into).collect())
                    }
                    _ => Entry::Text(
                        row.get(1)?,
                        Format {
                            html: row.get(3)?,
                            rtf: row.get(4)?,
                        },
                    ),
                })
            },
        )
    }

    pub fn html(&self, id: i64) -> rusqlite::Result<Option<Vec<u8>>> {
        self.conn
            .query_row("SELECT html FROM history WHERE id=?1", [id], |r| r.get(0))
    }

    pub fn thumbnail(&self, id: i64) -> rusqlite::Result<Option<Vec<u8>>> {
        self.conn
            .query_row("SELECT thumbnail FROM history WHERE id=?1", [id], |r| {
                r.get(0)
            })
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
        self.release_space();
        Ok(())
    }

    pub fn clear(&self) -> rusqlite::Result<()> {
        self.conn.execute("DELETE FROM history", [])?;
        self.release_space();
        Ok(())
    }

    pub fn set_limit(&mut self, limit: usize) -> rusqlite::Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("INSERT INTO settings (key,value) VALUES ('limit',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [limit.to_string()])?;
        prune(&tx, limit)?;
        tx.commit()?;
        self.limit = limit;
        self.release_space();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Store {
        fn record(&mut self, text: &str, now: i64) -> rusqlite::Result<bool> {
            self.record_text(text, Format::default(), now)
        }
    }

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
        assert_eq!(text(&db, page.items[0].id), "  你好\n世界  ");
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
    fn recopied_items_move_to_top_and_deleted_items_disappear() {
        let mut db = store();
        for n in 0..12 {
            db.record(&format!("item {n}"), n).unwrap();
        }
        let old_id = db.search("item 0", 0).unwrap().items[0].id;
        db.touch(old_id, 200).unwrap();
        assert_eq!(db.search("", 0).unwrap().items[0].id, old_id);
        db.delete(old_id).unwrap();
        assert_eq!(db.search("", 0).unwrap().items[0].preview, "item 11");
        db.clear().unwrap();
        assert!(db.search("", 0).unwrap().items.is_empty());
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

    fn text(db: &Store, id: i64) -> String {
        match db.entry(id).unwrap() {
            Entry::Text(text, _) => text,
            other => panic!("expected text, got {other:?}"),
        }
    }

    fn picture(size: usize) -> StoredImage {
        StoredImage {
            png: vec![7; size],
            thumbnail: vec![1, 2, 3],
            width: 640,
            height: 480,
        }
    }

    #[test]
    fn stores_images_and_files_next_to_text() {
        let mut db = store();
        db.record("图片 640×480", 1).unwrap();
        db.record_image(picture(10), 2).unwrap();
        db.record_image(picture(10), 3).unwrap();
        let files = vec!["/tmp/报告.pdf".to_string(), "/tmp/照片/".to_string()];
        db.record_files(files.clone(), 4).unwrap();
        let items = db.search("", 0).unwrap().items;
        let kinds: Vec<_> = items.iter().map(|item| item.kind.as_str()).collect();
        assert_eq!(kinds, ["files", "image", "text"]);
        assert_eq!(items[0].preview, "报告.pdf\n照片");
        assert_eq!(items[1].preview, "640×480");
        for word in ["图片", "image", "640"] {
            let found = db.search(word, 0).unwrap().items;
            assert!(found.iter().any(|item| item.kind == "image"), "{word}");
        }
        assert_eq!(db.entry(items[0].id).unwrap(), Entry::Files(files));
        assert_eq!(db.entry(items[1].id).unwrap(), Entry::Image(vec![7; 10]));
        assert_eq!(db.thumbnail(items[1].id).unwrap(), Some(vec![1, 2, 3]));
        assert_eq!(db.thumbnail(items[2].id).unwrap(), None);
        assert_eq!(db.search("报告", 0).unwrap().total, 1);
    }

    #[test]
    fn unlimited_history_never_prunes_and_custom_limits_do() {
        let mut db = store();
        db.set_limit(3).unwrap();
        for n in 0..5 {
            db.record(&format!("a{n}"), n).unwrap();
        }
        assert_eq!(db.count().unwrap(), 3);
        db.set_limit(UNLIMITED).unwrap();
        for n in 0..50 {
            db.record(&format!("b{n}"), 10 + n).unwrap();
        }
        assert_eq!(db.count().unwrap(), 53);
    }

    #[test]
    fn every_way_of_deleting_an_image_gives_its_disk_space_back() {
        const SIZE: usize = 3 * 1024 * 1024;
        let dir = tempfile::tempdir().unwrap();
        let mut db = Store::open(&dir.path().join("history.sqlite3")).unwrap();
        db.record("keep", 1).unwrap();
        let empty = db.disk_bytes();
        let add = |db: &mut Store, fill: u8| {
            let mut image = picture(SIZE);
            image.png.fill(fill);
            db.record_image(image, 10 + i64::from(fill)).unwrap();
        };
        let is_released = |db: &Store| db.disk_bytes() <= empty + 16 * 1024;

        add(&mut db, 1);
        assert!(db.disk_bytes() >= SIZE as u64);
        assert_eq!(db.image_bytes().unwrap(), SIZE as u64 + 3);
        db.delete(db.search("图片", 0).unwrap().items[0].id)
            .unwrap();
        assert!(is_released(&db), "delete: {}", db.disk_bytes());
        assert_eq!(db.image_bytes().unwrap(), 0);

        add(&mut db, 2);
        db.record("newer", 100).unwrap();
        db.set_limit(1).unwrap();
        assert!(is_released(&db), "limit: {}", db.disk_bytes());

        add(&mut db, 101);
        db.record("newest", 200).unwrap();
        assert!(is_released(&db), "prune: {}", db.disk_bytes());

        add(&mut db, 250);
        db.clear().unwrap();
        assert!(is_released(&db), "clear: {}", db.disk_bytes());
    }

    #[test]
    fn deleting_stays_fast_in_a_large_history() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Store::open(&dir.path().join("history.sqlite3")).unwrap();
        db.set_limit(UNLIMITED).unwrap();
        for n in 0..60u8 {
            let mut image = picture(4 * 1024 * 1024);
            image.png[0] = n;
            db.record_image(image, n.into()).unwrap();
        }
        let id = db.search("", 0).unwrap().items[30].id;
        let start = std::time::Instant::now();
        db.delete(id).unwrap();
        db.image_bytes().unwrap();
        let elapsed = start.elapsed();
        println!("deleted from {} bytes in {elapsed:?}", db.disk_bytes());
        assert!(elapsed < std::time::Duration::from_secs(1), "{elapsed:?}");
    }

    #[test]
    fn keeps_the_formatting_of_the_latest_copy() {
        let mut db = store();
        let format = || Format {
            html: Some(b"<b>hi</b>".to_vec()),
            rtf: Some(b"{\\rtf1 hi}".to_vec()),
        };
        db.record_text("hi", format(), 1).unwrap();
        let item = &db.search("", 0).unwrap().items[0];
        assert!(item.rich);
        let id = item.id;
        assert_eq!(db.html(id).unwrap(), format().html);
        assert_eq!(db.entry(id).unwrap(), Entry::Text("hi".into(), format()));
        db.record("hi", 2).unwrap();
        assert_eq!(db.count().unwrap(), 1);
        assert!(!db.search("", 0).unwrap().items[0].rich);
        assert_eq!(
            db.entry(id).unwrap(),
            Entry::Text("hi".into(), Format::default())
        );
    }

    #[test]
    fn upgrades_a_text_only_database_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.sqlite3");
        Connection::open(&path)
            .unwrap()
            .execute_batch(
                "CREATE TABLE history (
                     id INTEGER PRIMARY KEY AUTOINCREMENT, content TEXT NOT NULL,
                     digest TEXT NOT NULL UNIQUE, created_at INTEGER NOT NULL,
                     updated_at INTEGER NOT NULL, char_count INTEGER NOT NULL);
                 INSERT INTO history (content,digest,created_at,updated_at,char_count)
                     VALUES ('旧记录','x',1,1,3);
                 PRAGMA user_version=1;",
            )
            .unwrap();
        for _ in 0..2 {
            let db = Store::open(&path).unwrap();
            let item = &db.search("旧", 0).unwrap().items[0];
            assert_eq!(item.kind, "text");
            assert_eq!(text(&db, item.id), "旧记录");
        }
    }

    #[test]
    fn relabels_images_saved_before_translations() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.sqlite3");
        let mut db = Store::open(&path).unwrap();
        db.record_image(picture(10), 1).unwrap();
        db.conn
            .execute("UPDATE history SET content='图片 640×480'", [])
            .unwrap();
        drop(db);
        for _ in 0..2 {
            let db = Store::open(&path).unwrap();
            assert_eq!(db.search("image", 0).unwrap().items[0].preview, "640×480");
        }
    }
}
