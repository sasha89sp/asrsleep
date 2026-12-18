use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const DEFAULT_PORT: u16 = 8765;

/// Общий конфиг Windows-приложения, Android-приложения и Kotlin-виджета (`config.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    pub hour: u32,
    pub minute: u32,
    pub ip: String,
    pub port: u16,
    pub token: String,
    pub autostart: bool,
    pub lock_enabled: bool,
    pub lock_idle_minutes: u32,
    pub window_x: Option<i32>,
    pub window_y: Option<i32>,
    pub window_width: Option<u32>,
    pub window_height: Option<u32>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            hour: 2,
            minute: 0,
            ip: String::new(),
            port: DEFAULT_PORT,
            token: String::new(),
            autostart: false,
            lock_enabled: false,
            lock_idle_minutes: 50,
            window_x: None,
            window_y: None,
            window_width: None,
            window_height: None,
        }
    }
}

/// Случайный 6-значный код (источник случайности — RandomState, т.е. ОС).
#[cfg(target_os = "windows")]
pub fn generate_token() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::time::{SystemTime, UNIX_EPOCH};

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(482_915);
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u128(nanos);
    format!("{:06}", 100_000 + hasher.finish() % 900_000)
}

impl Config {
    /// Читает конфиг; если файла нет или он повреждён — создаёт значения по умолчанию.
    pub fn load_or_create(path: &Path) -> Self {
        if let Ok(content) = fs::read_to_string(path) {
            if let Ok(cfg) = serde_json::from_str::<Config>(&content) {
                return cfg;
            }
        }
        let cfg = Config::default();
        let _ = cfg.save(path);
        cfg
    }

    /// Атомарная запись (временный файл + переименование), чтобы виджет
    /// никогда не прочитал наполовину записанный файл.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json)?;
        fs::rename(&tmp, path)
    }
}
