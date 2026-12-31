//! 剪贴板历史：SQLite 存储，正文与图片都用 AES-256-GCM 加密。
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use hmac::{Hmac, Mac};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};

pub type Key = [u8; 32];

const DAY_MS: i64 = 24 * 3600 * 1000;
/// 保留多久、多少条；days 为 0 表示不按时间清理
#[derive(Clone, Copy)]
pub struct Keep { pub days: i64, pub count: i64 }
const KEEP_IMAGE_BYTES: i64 = 500 * 1024 * 1024;
/// 每条只取开头这么多参与搜索
const HEAD_BYTES: usize = 10 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipKind { Text, Image, File }

impl ClipKind {
    pub fn as_str(self) -> &'static str {
        match self { Self::Text => "text", Self::Image => "image", Self::File => "file" }
    }
    fn parse(s: &str) -> Self {
        match s { "image" => Self::Image, "file" => Self::File, _ => Self::Text }
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub id: i64,
    pub kind: ClipKind,
    /// 文本为正文开头；文件为每行一个路径；图片为尺寸
    pub head: String,
    pub size: i64,
    pub source: Option<String>,
    pub pinned: bool,
    pub used_at: i64,
}

#[derive(Debug)]
pub enum Error {
    /// 数据库是用另一把密钥写的
    WrongKey,
    Other(String),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self { Self::WrongKey => f.write_str("密钥不匹配"), Self::Other(e) => f.write_str(e) }
    }
}
impl From<rusqlite::Error> for Error { fn from(e: rusqlite::Error) -> Self { Self::Other(e.to_string()) } }
impl From<std::io::Error> for Error { fn from(e: std::io::Error) -> Self { Self::Other(e.to_string()) } }
type Result<T> = std::result::Result<T, Error>;

pub fn random_key() -> Key {
    let mut key = [0; 32];
    getrandom::fill(&mut key).expect("系统随机数不可用");
    key
}

pub fn exists(dir: &Path) -> bool { dir.join("history.db").exists() }

/// 删除全部历史，用于密钥丢失后重新开始。
pub fn destroy(dir: &Path) -> Result<()> {
    for name in ["history.db", "history.db-wal", "history.db-shm"] {
        let path = dir.join(name);
        if path.exists() { std::fs::remove_file(path)?; }
    }
    let images = dir.join("images");
    if images.exists() { std::fs::remove_dir_all(images)?; }
    Ok(())
}

pub struct History { db: Connection, images: PathBuf, cipher: Aes256Gcm, key: Key }

impl History {
    pub fn open(dir: &Path, key: Key) -> Result<Self> {
        let images = dir.join("images");
        std::fs::create_dir_all(&images)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
        let db = Connection::open(dir.join("history.db"))?;
        // secure_delete：删除的内容用零覆盖，不留在空闲页里
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA secure_delete=ON;
             CREATE TABLE IF NOT EXISTS meta (name TEXT PRIMARY KEY, value BLOB NOT NULL);
             CREATE TABLE IF NOT EXISTS clip (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               kind TEXT NOT NULL,
               body BLOB,              -- 密文；图片为 NULL，内容在 images/<content_hash>
               label TEXT,             -- 图片尺寸
               content_hash TEXT NOT NULL UNIQUE,
               byte_size INTEGER NOT NULL,
               source_app TEXT,
               pinned INTEGER NOT NULL DEFAULT 0,
               used_at INTEGER NOT NULL
             );",
        )?;
        let history = Self { db, images, cipher: Aes256Gcm::new(&key.into()), key };
        let check: Option<Vec<u8>> = history.db
            .query_row("SELECT value FROM meta WHERE name='key_check'", [], |r| r.get(0)).optional()?;
        match check {
            Some(value) => { history.decrypt(&value).map_err(|_| Error::WrongKey)?; }
            None => {
                history.db.execute("INSERT INTO meta VALUES ('key_check', ?)", [history.encrypt(b"ok")])?;
            }
        }
        Ok(history)
    }

    fn encrypt(&self, plain: &[u8]) -> Vec<u8> {
        let mut nonce = [0u8; 12];
        getrandom::fill(&mut nonce).expect("系统随机数不可用");
        let mut out = nonce.to_vec();
        out.extend(self.cipher.encrypt(Nonce::from_slice(&nonce), plain).expect("加密失败"));
        out
    }

    fn decrypt(&self, data: &[u8]) -> Result<Vec<u8>> {
        let bad = || Error::Other("内容已损坏，无法解密".into());
        let (nonce, body) = data.split_at_checked(12).ok_or_else(bad)?;
        self.cipher.decrypt(Nonce::from_slice(nonce), body).map_err(|_| bad())
    }

    /// 带密钥的哈希：拿到数据库的人不能靠它猜出内容。
    fn hash(&self, kind: ClipKind, body: &[u8]) -> String {
        let mut mac = <Hmac<sha2::Sha256> as Mac>::new_from_slice(&self.key).expect("长度固定");
        mac.update(kind.as_str().as_bytes());
        mac.update(body);
        mac.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect()
    }

    /// 内容相同的只更新时间，不新增。`label` 只用于图片。
    pub fn add(&self, kind: ClipKind, body: &[u8], label: Option<&str>, source: Option<&str>, now: i64) -> Result<i64> {
        let hash = self.hash(kind, body);
        let old: Option<i64> = self.db
            .query_row("SELECT id FROM clip WHERE content_hash=?", [&hash], |r| r.get(0)).optional()?;
        if let Some(id) = old {
            self.touch(id, now)?;
            return Ok(id);
        }
        let encrypted = self.encrypt(body);
        let stored = if kind == ClipKind::Image {
            std::fs::write(self.images.join(&hash), encrypted)?;
            None
        } else {
            Some(encrypted)
        };
        self.db.execute(
            "INSERT INTO clip (kind, body, label, content_hash, byte_size, source_app, used_at) VALUES (?,?,?,?,?,?,?)",
            params![kind.as_str(), stored, label, hash, body.len() as i64, source, now],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    /// 置顶的在前，其余按最近使用排列。单条损坏时跳过，不影响其他记录。
    pub fn list(&self) -> Result<Vec<Entry>> {
        let mut stmt = self.db.prepare(
            "SELECT id, kind, body, label, byte_size, source_app, pinned, used_at
             FROM clip ORDER BY pinned DESC, used_at DESC, id DESC")?;
        let rows = stmt.query_map([], |r| Ok((
            Entry {
                id: r.get(0)?,
                kind: ClipKind::parse(&r.get::<_, String>(1)?),
                head: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                size: r.get(4)?, source: r.get(5)?, pinned: r.get(6)?, used_at: r.get(7)?,
            },
            r.get::<_, Option<Vec<u8>>>(2)?,
        )))?;
        let mut out = Vec::new();
        for row in rows {
            let (mut entry, body) = row?;
            if let Some(body) = body {
                let Ok(mut plain) = self.decrypt(&body) else { continue };
                plain.truncate(HEAD_BYTES);
                entry.head = String::from_utf8_lossy(&plain).into_owned();
            }
            out.push(entry);
        }
        Ok(out)
    }

    /// 完整内容：文本为 UTF-8，文件为每行一个路径，图片为 PNG。
    pub fn body(&self, id: i64) -> Result<Vec<u8>> {
        let (body, hash): (Option<Vec<u8>>, String) = self.db
            .query_row("SELECT body, content_hash FROM clip WHERE id=?", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?.ok_or_else(|| Error::Other("该记录已不存在".into()))?;
        match body {
            Some(body) => self.decrypt(&body),
            None => self.decrypt(&std::fs::read(self.images.join(hash))?),
        }
    }

    pub fn touch(&self, id: i64, now: i64) -> Result<()> {
        self.db.execute("UPDATE clip SET used_at=? WHERE id=?", [now, id])?;
        Ok(())
    }

    pub fn set_pinned(&self, id: i64, on: bool) -> Result<()> {
        self.db.execute("UPDATE clip SET pinned=? WHERE id=?", params![on, id])?;
        Ok(())
    }

    pub fn delete(&self, id: i64) -> Result<()> { self.delete_where("id=?1", id) }

    /// 清空，置顶项保留。
    pub fn clear(&self) -> Result<()> { self.delete_where("pinned=0 AND ?1=0", 0) }

    /// 清理过期和超量的记录，置顶项不受影响。
    pub fn prune(&self, now: i64, keep: Keep) -> Result<()> {
        for (condition, arg) in Self::excess(now, keep) { self.delete_where(condition, arg)?; }
        Ok(())
    }

    /// 按这个设置会清理多少条，供用户改设置前确认。
    pub fn would_prune(&self, now: i64, keep: Keep) -> Result<i64> {
        let [(a, x), (b, y), (c, z)] = Self::excess(now, keep);
        let (b, c) = (b.replace("?1", "?2"), c.replace("?1", "?3"));
        Ok(self.db.query_row(&format!("SELECT COUNT(*) FROM clip WHERE ({a}) OR ({b}) OR ({c})"), [x, y, z], |r| r.get(0))?)
    }

    fn excess(now: i64, keep: Keep) -> [(&'static str, i64); 3] {
        [
            ("pinned=0 AND used_at < ?1", if keep.days == 0 { i64::MIN } else { now - keep.days * DAY_MS }),
            ("id IN (SELECT id FROM clip WHERE pinned=0 ORDER BY used_at DESC, id DESC LIMIT -1 OFFSET ?1)", keep.count),
            ("id IN (SELECT id FROM (SELECT id, SUM(byte_size) OVER (ORDER BY used_at DESC, id DESC) AS total
               FROM clip WHERE pinned=0 AND kind='image') WHERE total > ?1)", KEEP_IMAGE_BYTES),
        ]
    }

    fn delete_where(&self, condition: &str, arg: i64) -> Result<()> {
        let mut stmt = self.db.prepare(&format!("DELETE FROM clip WHERE {condition} RETURNING kind, content_hash"))?;
        let gone = stmt.query_map([arg], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (kind, hash) in gone {
            if kind == "image" { let _ = std::fs::remove_file(self.images.join(hash)); }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ClipKind::*;
    const NOW: i64 = 1_800_000_000_000;
    const KEEP: Keep = Keep { days: 30, count: 1000 };

    fn open(dir: &Path) -> History { History::open(dir, [7; 32]).unwrap() }
    fn heads(h: &History) -> Vec<String> { h.list().unwrap().into_iter().map(|e| e.head).collect() }

    #[test]
    fn survives_restart_and_dedupes() {
        let dir = tempfile::tempdir().unwrap();
        let h = open(dir.path());
        let a = h.add(Text, "甲".as_bytes(), None, Some("备忘录"), NOW).unwrap();
        h.add(Text, b"b", None, None, NOW + 1).unwrap();
        assert_eq!(h.add(Text, "甲".as_bytes(), None, None, NOW + 2).unwrap(), a);
        drop(h);
        let h = open(dir.path());
        assert_eq!(heads(&h), ["甲", "b"]);
        assert_eq!(h.body(a).unwrap(), "甲".as_bytes());
        assert_eq!(h.list().unwrap()[0].source.as_deref(), Some("备忘录"));
    }

    #[test]
    fn nothing_readable_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let h = open(dir.path());
        let secret = b"TOP-SECRET-MARKER";
        h.add(Text, secret, None, None, NOW).unwrap();
        h.add(Image, secret, Some("1×1"), None, NOW).unwrap();
        let mut files = 0;
        for d in [dir.path().to_path_buf(), dir.path().join("images")] {
            for f in std::fs::read_dir(d).unwrap().flatten().filter(|f| f.path().is_file()) {
                files += 1;
                let data = std::fs::read(f.path()).unwrap();
                assert!(!data.windows(secret.len()).any(|w| w == secret), "{:?}", f.path());
            }
        }
        assert!(files >= 2);
    }

    #[test]
    fn wrong_key_is_reported_and_keeps_data() {
        let dir = tempfile::tempdir().unwrap();
        open(dir.path()).add(Text, b"x", None, None, NOW).unwrap();
        assert!(matches!(History::open(dir.path(), [8; 32]), Err(Error::WrongKey)));
        assert_eq!(heads(&open(dir.path())), ["x"]);
    }

    #[test]
    fn pinned_first_and_kept_by_clear_and_prune() {
        let dir = tempfile::tempdir().unwrap();
        let h = open(dir.path());
        let old = h.add(Text, b"pinned", None, None, NOW - 90 * DAY_MS).unwrap();
        h.set_pinned(old, true).unwrap();
        h.add(Text, b"expired", None, None, NOW - 31 * DAY_MS).unwrap();
        h.add(Text, b"fresh", None, None, NOW).unwrap();
        h.prune(NOW, KEEP).unwrap();
        assert_eq!(heads(&h), ["pinned", "fresh"]);
        assert_eq!(h.would_prune(NOW + 2 * DAY_MS, Keep { days: 1, count: 9 }).unwrap(), 1);
        assert_eq!(h.would_prune(NOW + 2 * DAY_MS, Keep { days: 0, count: 0 }).unwrap(), 1);
        assert_eq!(h.would_prune(NOW + 999 * DAY_MS, Keep { days: 0, count: 9 }).unwrap(), 0);
        h.prune(NOW + 999 * DAY_MS, Keep { days: 0, count: 9 }).unwrap();
        assert_eq!(heads(&h), ["pinned", "fresh"]);
        h.clear().unwrap();
        assert_eq!(heads(&h), ["pinned"]);
    }

    #[test]
    fn prune_limits_count() {
        let dir = tempfile::tempdir().unwrap();
        let h = open(dir.path());
        h.db.execute_batch("BEGIN").unwrap();
        for i in 0..KEEP.count + 5 { h.add(Text, i.to_string().as_bytes(), None, None, NOW + i).unwrap(); }
        h.db.execute_batch("COMMIT").unwrap();
        h.prune(NOW, KEEP).unwrap();
        let left = heads(&h);
        assert_eq!(left.len() as i64, KEEP.count);
        assert_eq!(left.last().unwrap(), "5"); // 删的是最旧的
    }

    #[test]
    fn deleting_image_removes_its_file() {
        let dir = tempfile::tempdir().unwrap();
        let h = open(dir.path());
        let id = h.add(Image, b"png", Some("2×2"), None, NOW).unwrap();
        assert_eq!(h.body(id).unwrap(), b"png");
        h.delete(id).unwrap();
        assert_eq!(std::fs::read_dir(dir.path().join("images")).unwrap().count(), 0);
        assert!(h.body(id).is_err());
    }

    #[test]
    fn destroy_allows_new_key() {
        let dir = tempfile::tempdir().unwrap();
        open(dir.path()).add(Text, b"x", None, None, NOW).unwrap();
        destroy(dir.path()).unwrap();
        assert!(History::open(dir.path(), [9; 32]).unwrap().list().unwrap().is_empty());
    }
}
