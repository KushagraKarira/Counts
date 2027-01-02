use crate::DbError;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Local workstation configuration stored in the OS config directory
/// (XDG config on GNOME Linux, `%APPDATA%` on Windows 11).
/// Passwords are never persisted to disk by default unless the user opts in via env var `COUNTS_DATABASE_URL`.
fn default_true() -> bool {
    true
}

/// Workstation color theme preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    Auto,
    Light,
    Dark,
}

impl ThemeMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (Follow OS)",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    pub const ALL: [ThemeMode; 3] = [Self::Auto, Self::Light, Self::Dark];
}

/// Thermal printer output transport mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrinterMode {
    /// Sends raw ESC/POS bytes to an OS printer queue (Windows driver / CUPS `lp -d <name> -o raw`).
    /// Recommended for USB/Bluetooth thermal printers with OS driver installed.
    #[default]
    SystemQueue,
    /// Writes raw ESC/POS bytes directly to a device node / COM port (e.g. `/dev/usb/lp0`, `/dev/rfcomm0`, `COM3`).
    DevicePath,
    /// Sends raw ESC/POS bytes over TCP port 9100 (LAN / Wi-Fi thermal printers).
    RawTcp,
    /// Saves `.bin` ESC/POS file instead of sending directly to hardware.
    SaveFile,
}

impl PrinterMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::SystemQueue => "OS Printer Queue (USB / Bluetooth driver)",
            Self::DevicePath => "Direct Device / Port (/dev/usb/lp0, COM3)",
            Self::RawTcp => "Network Raw TCP (IP:9100)",
            Self::SaveFile => "Save .bin File (Manual)",
        }
    }

    pub const ALL: [PrinterMode; 4] = [
        Self::SystemQueue,
        Self::DevicePath,
        Self::RawTcp,
        Self::SaveFile,
    ];
}

fn default_one_copy() -> u8 {
    1
}

fn default_backup_keep_count() -> u16 {
    24
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub host: String,
    pub port: u16,
    pub database: String,
    pub username: String,
    pub ssl_mode: String,
    pub workstation_label: String,
    pub operator_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_login_username: Option<String>,
    #[serde(default = "default_true")]
    pub auto_connect: bool,
    #[serde(default)]
    pub remember_db_password: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_db_password: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_firm_id: Option<uuid::Uuid>,
    #[serde(default)]
    pub theme_mode: ThemeMode,
    /// Legacy boolean kept optional for backwards-compatible deserialization of older config files.
    #[serde(default, skip_serializing)]
    pub dark_mode: Option<bool>,
    pub thermal_width_mm: u16,
    pub default_printer_target: String,
    #[serde(default)]
    pub printer_mode: PrinterMode,
    #[serde(default = "default_one_copy")]
    pub printer_copies: u8,
    #[serde(default)]
    pub printer_auto_cut: bool,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default = "default_true")]
    pub auto_download_updates: bool,
    #[serde(default = "default_true")]
    pub auto_backup_enabled: bool,
    #[serde(default)]
    pub auto_backup_dir: String,
    #[serde(default = "default_backup_keep_count")]
    pub auto_backup_keep_count: u16,
}

impl Default for AppConfig {
    fn default() -> Self {
        let host_label = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_else(|_| "counter-1".to_string());
        Self {
            host: "192.168.1.31".to_string(),
            port: 5432,
            database: "counts_mandi".to_string(),
            username: "counts_user".to_string(),
            ssl_mode: "prefer".to_string(),
            workstation_label: host_label,
            operator_name: "Owner".to_string(),
            default_login_username: None,
            auto_connect: true,
            remember_db_password: false,
            saved_db_password: None,
            active_firm_id: None,
            theme_mode: ThemeMode::Auto,
            dark_mode: None,
            thermal_width_mm: 58, // 58mm / 2 inch, 32 cols
            default_printer_target: String::new(),
            printer_mode: PrinterMode::SystemQueue,
            printer_copies: 1,
            printer_auto_cut: false, // Manual tear bar by default
            auto_check_updates: true,
            auto_download_updates: true,
            auto_backup_enabled: true,
            auto_backup_dir: String::new(),
            auto_backup_keep_count: default_backup_keep_count(),
        }
    }
}

impl AppConfig {
    pub fn config_path() -> Option<PathBuf> {
        ProjectDirs::from("in", "counts", "Counts").map(|d| d.config_dir().join("config.json"))
    }

    pub fn default_backup_dir() -> PathBuf {
        ProjectDirs::from("in", "counts", "Counts")
            .map(|d| d.data_local_dir().join("backups"))
            .unwrap_or_else(|| std::env::temp_dir().join("counts-backups"))
    }

    pub fn effective_backup_dir(&self) -> PathBuf {
        let trimmed = self.auto_backup_dir.trim();
        if trimmed.is_empty() {
            Self::default_backup_dir()
        } else {
            PathBuf::from(trimmed)
        }
    }

    pub fn from_json_str(raw: &str) -> Self {
        let has_theme_mode = serde_json::from_str::<serde_json::Value>(raw)
            .ok()
            .and_then(|v| v.get("theme_mode").cloned())
            .is_some();
        let mut cfg: Self = serde_json::from_str(raw).unwrap_or_default();
        if !has_theme_mode
            && let Some(legacy_dark) = cfg.dark_mode
        {
            cfg.theme_mode = if legacy_dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            };
        }
        cfg.dark_mode = None;
        cfg
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        Self::from_json_str(&raw)
    }

    pub fn save(&self) -> Result<PathBuf, DbError> {
        let path = Self::config_path()
            .ok_or_else(|| DbError::Config("Could not determine OS config directory".into()))?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| DbError::Config(format!("Serialize config failed: {e}")))?;
        fs::write(&path, json)?;
        #[cfg(unix)]
        if self.saved_db_password.is_some() {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
        }
        Ok(path)
    }

    pub fn has_env_database_url() -> bool {
        std::env::var("COUNTS_DATABASE_URL")
            .ok()
            .is_some_and(|v| !v.trim().is_empty())
    }

    /// Returns the PostgreSQL URL to auto-connect with on startup, if configured.
    pub fn auto_connect_url(&self) -> Option<String> {
        if !self.auto_connect {
            return None;
        }
        if let Ok(env_url) = std::env::var("COUNTS_DATABASE_URL")
            && !env_url.trim().is_empty()
        {
            return Some(env_url);
        }
        if self.remember_db_password
            && let Some(ref pw) = self.saved_db_password
            && !pw.is_empty()
            && !self.host.trim().is_empty()
        {
            return Some(self.postgres_url(pw));
        }
        None
    }

    pub fn postgres_url(&self, password: &str) -> String {
        if let Ok(env_url) = std::env::var("COUNTS_DATABASE_URL")
            && !env_url.trim().is_empty()
            && password.is_empty()
        {
            return env_url;
        }
        let encoded_user = percent_encode(&self.username);
        let encoded_pass = percent_encode(password);
        let encoded_db = percent_encode(&self.database);
        format!(
            "postgres://{encoded_user}:{encoded_pass}@{}:{}/{encoded_db}?sslmode={}",
            self.host.trim(),
            self.port,
            self.ssl_mode.trim()
        )
    }
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_mode_defaults_to_auto_and_migrates_legacy_dark_mode() {
        assert_eq!(AppConfig::default().theme_mode, ThemeMode::Auto);

        let legacy_dark = r#"{
            "host": "127.0.0.1", "port": 5432, "database": "counts_mandi",
            "username": "counts_user", "ssl_mode": "prefer",
            "workstation_label": "pc1", "operator_name": "Owner",
            "dark_mode": true, "thermal_width_mm": 80, "default_printer_target": ""
        }"#;
        let parsed = AppConfig::from_json_str(legacy_dark);
        assert_eq!(parsed.theme_mode, ThemeMode::Dark);

        let legacy_light = legacy_dark.replace("true", "false");
        assert_eq!(
            AppConfig::from_json_str(&legacy_light).theme_mode,
            ThemeMode::Light
        );
    }
}
