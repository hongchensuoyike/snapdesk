//! 配置读写：~/Library/Application Support/SnapDesk/config.json，原子写入。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::i18n::{Key, tf};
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
}
