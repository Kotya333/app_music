//! Token storage:
//! - Windows: %APPDATA%\yandex-music-rust\token.txt
//! - Linux/macOS: ~/.config/yandex-music-rust/token.txt (mode 0600 on unix)
//! Also honours the YM_TOKEN environment variable (takes precedence).

use std::path::PathBuf;

pub fn config_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("yandex-music-rust");
        }
    }
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                return PathBuf::from(appdata).join("yandex-music-rust");
            }
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            if !profile.trim().is_empty() {
                return PathBuf::from(profile).join(".config").join("yandex-music-rust");
            }
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            return PathBuf::from(home).join(".config").join("yandex-music-rust");
        }
    }
    PathBuf::from(".yandex-music-rust")
}

pub fn token_path() -> PathBuf {
    config_dir().join("token.txt")
}

pub fn load_token() -> Option<String> {
    if let Ok(t) = std::env::var("YM_TOKEN") {
        let t = t.trim().to_string();
        if !t.is_empty() {
            return Some(t);
        }
    }
    let text = std::fs::read_to_string(token_path()).ok()?;
    let t = text.trim().to_string();
    if t.is_empty() {
        None
    } else {
        Some(t)
    }
}

pub fn save_token(token: &str) -> Result<(), String> {
    let dir = config_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("не создать папку конфига: {e}"))?;
    let path = token_path();
    std::fs::write(&path, token.trim()).map_err(|e| format!("не сохранить токен: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub fn clear_token() {
    let _ = std::fs::remove_file(token_path());
}
