//! 配置读写：~/Library/Application Support/SnapDesk/config.json，原子写入。
//! 运行期的配置只有一个所有者 `ConfigStore`：所有修改都先成功落盘再提交内存。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::i18n::{Key, Lang, tf};
use crate::model::Config;

/// 配置目录；可用 SNAPDESK_CONFIG_DIR 覆盖（测试或临时配置用）。
pub fn config_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("SNAPDESK_CONFIG_DIR") {
        if !dir.is_empty() { return PathBuf::from(dir); }
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    home.join("Library").join("Application Support").join("SnapDesk")
}

pub fn config_path() -> PathBuf { config_dir().join("config.json") }

/// 读取配置；文件缺失或损坏时退回内置预设（不覆盖损坏的文件，用户还能自己修）。
/// 首次启动（还没有配置文件）默认跟随系统语言。
pub fn load() -> Config {
    let path = config_path();
    if !path.exists() {
        return Config { language: "auto".into(), ..Config::default() };
    }
    load_from(&path)
}

pub fn load_from(path: &Path) -> Config {
    match fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<Config>(&text) {
            Ok(mut config) => {
                let before = config.clone();
                config.normalize();
                // 旧默认快捷键等迁移结果立即落盘，避免磁盘上一直留着旧值。
                if config != before {
                    if let Err(err) = save_to(path, &config) {
                        eprintln!("snapdesk: 迁移后的配置写回失败（不影响本次运行）：{err}");
                    }
                }
                config
            }
            Err(err) => {
                eprintln!("snapdesk: 配置文件无法解析（{}），先用内置预设：{err}", path.display());
                Config::default()
            }
        },
        Err(_) => Config::default(),
    }
}

/// 原子写入：先写同目录临时文件再 rename。
pub fn save(config: &Config) -> Result<(), String> { save_to(&config_path(), config) }

pub fn save_to(path: &Path, config: &Config) -> Result<(), String> {
    let lang = config.lang();
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| {
            tf(lang, Key::SaveMkdir, &[&dir.display().to_string(), &e.to_string()])
        })?;
    }
    let json = serde_json::to_string_pretty(config).map_err(|e| {
        tf(lang, Key::SaveSerialize, &[&e.to_string()])
    })?;
    write_atomic(path, json.as_bytes()).map_err(|e| {
        tf(lang, Key::SaveFailed, &[&path.display().to_string(), &e.to_string()])
    })
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)
}

type ChangeListener = Arc<dyn Fn() + Send + Sync + 'static>;

/// 共享的配置状态：整个应用唯一的配置所有者。
/// - State / Engine / 系统栏 / 桌面编辑器都读写同一个 store，不再互相同步配置副本；
/// - 修改走 `update`：持久化模式下**先原子写盘成功再提交内存**，写盘失败时内存保持不变；
/// - 每次真正变化递增 `seq`（主窗口 poll 用它在有外部修改时刷新），并通知订阅者（系统栏菜单）。
pub struct ConfigStore {
    inner: Mutex<Config>,
    seq: AtomicU64,
    /// None 表示只存在内存里（无窗口模式 / 单测 / 预览），不读写磁盘。
    path: Option<PathBuf>,
    listeners: Mutex<Vec<ChangeListener>>,
}

impl ConfigStore {
    /// 只存在内存里的配置（无窗口模式 / 单测 / 预览）。
    pub fn in_memory(config: Config) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(config),
            seq: AtomicU64::new(0),
            path: None,
            listeners: Mutex::new(Vec::new()),
        })
    }

    /// 持久化到指定配置文件；真实运行传 `config_path()`，测试传临时路径。
    pub fn at_path(config: Config, path: PathBuf) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(config),
            seq: AtomicU64::new(0),
            path: Some(path),
            listeners: Mutex::new(Vec::new()),
        })
    }

    pub fn snapshot(&self) -> Config {
        self.inner.lock().map(|c| c.clone()).unwrap_or_default()
    }

    /// 配置内容每变化一次递增 1。
    pub fn seq(&self) -> u64 { self.seq.load(Ordering::SeqCst) }

    pub fn lang(&self) -> Lang { self.snapshot().lang() }

    /// 注册配置变更回调（系统栏菜单刷新用）。
    pub fn subscribe(&self, listener: ChangeListener) {
        if let Ok(mut list) = self.listeners.lock() { list.push(listener); }
    }

    /// 修改配置：先写盘后提交内存。配置没有变化时什么都不做（不写盘、不递增 seq、不通知）。
    pub fn update(&self, f: impl FnOnce(&mut Config)) -> Result<Config, String> {
        let Ok(mut current) = self.inner.lock() else { return Err("配置状态不可用".into()) };
        let mut next = current.clone();
        f(&mut next);
        if next == *current { return Ok(next); }
        if let Some(path) = &self.path { save_to(path, &next)?; }
        *current = next.clone();
        self.seq.fetch_add(1, Ordering::SeqCst);
        drop(current);
        let listeners: Vec<ChangeListener> = self.listeners.lock().map(|l| l.clone()).unwrap_or_default();
        for listener in listeners { listener(); }
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_through_disk() {
        let dir = std::env::temp_dir().join(format!("snapdesk-store-test-{}", std::process::id()));
        let path = dir.join("nested").join("config.json");
        let mut config = Config::default();
        config.active = "preset-quad".into();
        config.enabled = false;
        config.active_layout_mut().name = "我的四宫格".into();
        save_to(&path, &config).unwrap();
        let loaded = load_from(&path);
        assert_eq!(loaded, config);
        assert!(!path.with_extension("json.tmp").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn loading_old_config_migrates_hotkey_on_disk() {
        let dir = std::env::temp_dir().join(format!("snapdesk-store-migrate-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let mut old = Config::default();
        old.hotkey = "ctrl+alt+s".into();
        old.active = "preset-work".into();
        fs::write(&path, serde_json::to_string_pretty(&old).unwrap()).unwrap();
        let loaded = load_from(&path);
        assert_eq!(loaded.hotkey, "ctrl+alt");
        assert_eq!(loaded.active, "preset-work");
        // 迁移后的值已经写回磁盘
        let on_disk: Config = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(on_disk.hotkey, "ctrl+alt");
        let loaded_again = load_from(&path);
        assert_eq!(loaded_again, loaded);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn broken_json_falls_back_to_default() {
        let dir = std::env::temp_dir().join(format!("snapdesk-store-broken-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        fs::write(&path, "{ not json").unwrap();
        assert_eq!(load_from(&path), Config::default());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_store_commits_after_save_and_reverts_on_failure() {
        use std::sync::atomic::AtomicUsize;

        let dir = std::env::temp_dir().join(format!("snapdesk-store-owner-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("config.json");
        let store = ConfigStore::at_path(Config::default(), path.clone());
        let hits = Arc::new(AtomicUsize::new(0));
        let counter = hits.clone();
        store.subscribe(Arc::new(move || { counter.fetch_add(1, Ordering::SeqCst); }));

        // 成功：先落盘再提交内存，递增 seq 并通知订阅者。
        let seq0 = store.seq();
        let saved = store.update(|c| c.active = "preset-quad".into()).unwrap();
        assert_eq!(saved.active, "preset-quad");
        assert!(store.seq() > seq0);
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        let on_disk: Config = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(on_disk.active, "preset-quad");
        assert_eq!(store.snapshot().active, "preset-quad");

        // 没有变化：不写盘、不递增 seq、不通知。
        let seq1 = store.seq();
        store.update(|_| {}).unwrap();
        assert_eq!(store.seq(), seq1);
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        // 写盘失败：内存、seq、订阅者都不变（把父目录换成普通文件让写盘失败）。
        fs::remove_dir_all(&dir).unwrap();
        fs::write(&dir, b"blocker").unwrap();
        let before = store.snapshot();
        let err = store.update(|c| c.active = "preset-work".into()).unwrap_err();
        assert!(!err.is_empty());
        assert_eq!(store.snapshot(), before);
        assert_eq!(store.seq(), seq1);
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        let _ = fs::remove_file(&dir);
    }

    #[test]
    fn in_memory_store_never_touches_disk() {
        let store = ConfigStore::in_memory(Config::default());
        let updated = store.update(|c| c.enabled = false).unwrap();
        assert!(!updated.enabled);
        assert!(!store.snapshot().enabled);
        assert_eq!(store.seq(), 1);
    }
}
