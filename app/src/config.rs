//! Необязательный config.json: путь для сохранения видео.

use std::path::{Path, PathBuf};

pub fn load(root: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(root.join("config.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let raw = value.get("download_dir")?.as_str()?.trim();
    if raw.is_empty() {
        return None;
    }
    let path = PathBuf::from(raw);
    Some(if path.is_absolute() {
        path
    } else {
        root.join(path)
    })
}

/// Создаёт config.json с пустым значением (пусто = системные «Загрузки»).
pub fn ensure_file(root: &Path) {
    let file = root.join("config.json");
    if file.exists() {
        return;
    }
    let _ = std::fs::write(file, "{\n  \"download_dir\": \"\"\n}\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_absolute_path() {
        let dir = std::env::temp_dir().join(format!("ytdz_cfg_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.json"), r#"{"download_dir":"D:\\Video"}"#).unwrap();
        let path = load(&dir).unwrap();
        assert_eq!(path, PathBuf::from(r"D:\Video"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_config() {
        let dir = std::env::temp_dir().join(format!("ytdz_none_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(load(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_means_default() {
        let dir = std::env::temp_dir().join(format!("ytdz_empty_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.json"), r#"{"download_dir":""}"#).unwrap();
        assert!(load(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
