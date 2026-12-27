//! 本地配置读写（仅写工作目录内 app/config.json，原子替换）。
use crate::types::AppConfig;
use std::path::Path;
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::{
    MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
};

fn clamp_config(cfg: &mut AppConfig) {
    if !cfg.window_size.0.is_finite() || cfg.window_size.0 < 800.0 {
        cfg.window_size.0 = 800.0;
    }
    if !cfg.window_size.1.is_finite() || cfg.window_size.1 < 520.0 {
        cfg.window_size.1 = 520.0;
    }
    cfg.mute_restore_volume = cfg.mute_restore_volume.clamp(1, 16);
}

fn load_config_from(path: &Path) -> AppConfig {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(_) => return AppConfig::default(),
    };
    let mut cfg: AppConfig = match serde_json::from_str(&text) {
        Ok(c) => c,
        Err(_) => return AppConfig::default(),
    };
    clamp_config(&mut cfg);
    cfg
}

fn save_config_to(path: &Path, cfg: &AppConfig) -> Result<(), String> {
    let mut clean = cfg.clone();
    clamp_config(&mut clean);
    let json = serde_json::to_string_pretty(&clean)
        .map_err(|e| format!("序列化配置失败：{e}"))?;

    #[cfg(target_os = "macos")]
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("创建配置目录失败：{e}"))?;
    }
    let tmp_path = path.with_extension("json.tmp");
    std::fs::write(&tmp_path, json.as_bytes())
        .map_err(|e| format!("写入临时配置文件 {} 失败：{e}", tmp_path.display()))?;

    if let Err(rename_err) = move_file_replace(&tmp_path, path) {
        // 兜底：直接 rename，再不行先删旧文件再 rename
        if std::fs::rename(&tmp_path, path).is_err() {
            let _ = std::fs::remove_file(path);
            if let Err(e) = std::fs::rename(&tmp_path, path) {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(format!(
                    "替换配置文件 {} 失败：{e}（原子替换错误：{rename_err}）",
                    path.display()
                ));
            }
        }
    }

    // 清理可能残留的临时文件
    if tmp_path.exists() {
        let _ = std::fs::remove_file(&tmp_path);
    }
    Ok(())
}

#[cfg(windows)]
fn move_file_replace(from: &Path, to: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    let from_wide: Vec<u16> = from.as_os_str().encode_wide().chain(Some(0)).collect();
    let to_wide: Vec<u16> = to.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: 传入以 NUL 结尾的宽字符串指针，指针在调用期间有效。
    let ok = unsafe {
        MoveFileExW(
            from_wide.as_ptr(),
            to_wide.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok != 0 {
        Ok(())
    } else {
        Err(format!("MoveFileExW 失败（错误码 {}）", unsafe {
            windows_sys::Win32::Foundation::GetLastError()
        }))
    }
}

#[cfg(not(windows))]
fn move_file_replace(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::rename(from, to).map_err(|e| e.to_string())
}

pub fn load_config() -> AppConfig {
    load_config_from(&AppConfig::path())
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    save_config_to(&AppConfig::path(), cfg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn test_path(tag: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        // 放在工作目录内，避免污染真实 config.json 与系统临时目录
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "target/test-config-{tag}-{}-{nanos}.json",
            std::process::id()
        ))
    }

    #[test]
    fn load_missing_returns_default() {
        let p = test_path("missing");
        assert_eq!(load_config_from(&p), AppConfig::default());
    }

    #[test]
    fn save_and_load_roundtrip_with_clamp() {
        let p = test_path("roundtrip");
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let cfg = AppConfig {
            window_pos: Some((12.0, 34.0)),
            window_size: (640.0, 300.0),
            mute_restore_volume: 0,
        };
        save_config_to(&p, &cfg).expect("save ok");
        let loaded = load_config_from(&p);
        assert_eq!(loaded.window_pos, Some((12.0, 34.0)));
        assert_eq!(loaded.window_size, (800.0, 520.0));
        assert_eq!(loaded.mute_restore_volume, 1);
        assert!(!p.with_extension("json.tmp").exists());

        // 覆盖已存在文件测试原子替换
        let cfg2 = AppConfig {
            window_pos: None,
            window_size: (1280.0, 720.0),
            mute_restore_volume: 20,
        };
        save_config_to(&p, &cfg2).expect("overwrite ok");
        let loaded2 = load_config_from(&p);
        assert_eq!(loaded2.window_size, (1280.0, 720.0));
        assert_eq!(loaded2.mute_restore_volume, 16);

        // 损坏 JSON 回退默认
        std::fs::write(&p, "{not valid json").expect("write bad json");
        assert_eq!(load_config_from(&p), AppConfig::default());

        let _ = std::fs::remove_file(&p);
    }
}
