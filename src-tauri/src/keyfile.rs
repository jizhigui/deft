//! macOS：剪贴板历史的密钥放在数据目录的 history.key 里，只有本人账号能读。
//! 钥匙串按每版程序的哈希放行，自签名的应用每次更新都会弹密码框，所以不再用它；旧版本留在里面的密钥只搬这一次，原件不删。
use launcher_core::history::{self, History, Key};
use std::fs;
use std::io::{ErrorKind, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

const NAME: &str = "history.key";

/// 打开历史。old：读钥匙串里的旧密钥，没有这一条时返回 None；会弹密码框，只在非读不可时才调用。
pub fn open(dir: &Path, old: impl FnOnce() -> Result<Option<Key>, String>) -> Result<History, String> {
    let with = |key| History::open(dir, key).map_err(|e| e.to_string());
    if let Some(key) = read(dir)? { return with(key); }
    if history::exists(dir) {
        // 有旧数据却没有密钥时不能悄悄换新的，否则旧记录永远打不开
        let key = old()?.ok_or("找不到解锁历史的密钥")?;
        let opened = with(key)?; // 先证明它能打开旧记录，再存成文件
        if let Err(e) = write(dir, &key) { eprintln!("密钥没能存成文件，下次再搬：{e}"); }
        return Ok(opened);
    }
    let key = history::random_key();
    write(dir, &key).map_err(|e| format!("无法保存密钥：{e}"))?;
    with(key)
}

/// 用户确认清空重建之后：旧密钥已经没有东西可解，坏掉的密钥文件也不能再挡路
pub fn forget(dir: &Path) -> std::io::Result<()> {
    match fs::remove_file(dir.join(NAME)) { Err(e) if e.kind() != ErrorKind::NotFound => Err(e), _ => Ok(()) }
}

fn read(dir: &Path) -> Result<Option<Key>, String> {
    match fs::read(dir.join(NAME)) {
        Ok(bytes) => bytes.try_into().map(Some).map_err(|_| "密钥文件已损坏".into()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("无法读取密钥：{e}")),
    }
}

/// 先完整写好临时文件再改名，中途断电也不会留下半个密钥
fn write(dir: &Path, key: &Key) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let temp = dir.join(format!("{NAME}.{}.tmp", std::process::id()));
    let _ = fs::remove_file(&temp);
    let save = || -> std::io::Result<()> {
        let mut file = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&temp)?;
        file.write_all(key)?;
        file.sync_all()?;
        fs::rename(&temp, dir.join(NAME))?;
        fs::File::open(dir)?.sync_all()
    };
    if let Err(e) = save() { let _ = fs::remove_file(&temp); return Err(e.to_string()); }
    if read(dir)? == Some(*key) { Ok(()) } else { Err("写入后核对不一致".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use launcher_core::history::ClipKind;
    use std::os::unix::fs::PermissionsExt;

    const OLD: Key = [7; 32];
    fn never() -> Result<Option<Key>, String> { panic!("不该读钥匙串") }
    /// 旧版本留下的数据：有一条记录，密钥不在文件里
    fn old_data() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        History::open(dir.path(), OLD).unwrap().add(ClipKind::Text, "旧记录".as_bytes(), None, None, 1).unwrap();
        dir
    }
    fn files(dir: &Path) -> Vec<String> { fs::read_dir(dir).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).filter(|n| n.contains(".key")).collect() }

    #[test]
    fn moves_the_old_key_once() {
        let dir = old_data();
        drop(open(dir.path(), || Ok(Some(OLD))).unwrap());
        assert_eq!(fs::read(dir.path().join(NAME)).unwrap(), OLD);
        assert_eq!(fs::metadata(dir.path().join(NAME)).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(files(dir.path()), [NAME]); // 没留下临时文件
        open(dir.path(), never).unwrap(); // 以后不再碰钥匙串，旧数据照样打得开
    }

    #[test]
    fn a_refused_or_missing_or_wrong_old_key_changes_nothing() {
        let dir = old_data();
        assert!(open(dir.path(), || Err("用户拒绝".into())).is_err());
        assert!(open(dir.path(), || Ok(None)).is_err());
        assert!(open(dir.path(), || Ok(Some([8; 32]))).is_err());
        assert!(files(dir.path()).is_empty());
        open(dir.path(), || Ok(Some(OLD))).unwrap(); // 下次允许了就好
    }

    #[test]
    fn a_damaged_key_file_is_reported_not_replaced() {
        let dir = old_data();
        fs::write(dir.path().join(NAME), [1; 5]).unwrap();
        assert!(open(dir.path(), never).is_err());
        assert_eq!(fs::read(dir.path().join(NAME)).unwrap(), [1; 5]);
        history::destroy(dir.path()).unwrap();
        forget(dir.path()).unwrap();
        open(dir.path(), never).unwrap(); // 用户确认重建后能重新开始
    }

    #[test]
    fn still_opens_when_the_key_file_cannot_be_written() {
        let dir = old_data();
        fs::create_dir(dir.path().join(format!("{NAME}.{}.tmp", std::process::id()))).unwrap(); // 占住临时文件的名字
        open(dir.path(), || Ok(Some(OLD))).unwrap();
        assert!(!dir.path().join(NAME).exists());
    }

    #[test]
    fn a_new_user_never_sees_the_keychain() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        drop(open(&data, never).unwrap());
        assert_eq!(fs::read(data.join(NAME)).unwrap().len(), 32);
        open(&data, never).unwrap();
    }
}
