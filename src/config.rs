use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub enabled: bool,
    pub hour: u32,
    pub minute: u32,
    pub ip: String,
    pub port: u16,
    pub token: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            hour: 2,
            minute: 0,
            ip: "192.168.1.100".to_string(),
            port: 8765,
            token: generate_token(),
        }
    }
}

fn generate_token() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(482915);
    let code = 100_000 + (nanos % 900_000);
    format!("{:06}", code)
}

impl Config {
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

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let json = serde_json::to_string_pretty(self)?;
        fs::write(path, json)
    }
}
