use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

fn default_true() -> bool {
    true
}
fn default_alert_pct() -> u32 {
    80
}
fn default_smtp_port() -> u16 {
    587
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Settings {
    pub mini_mode: String,
    pub speed_units: String,
    pub time_format: String,
    pub cleanup_uninstalled: bool,
    pub cleanup_inactive: bool,
    pub cleanup_threshold_days: u32,
    pub sort_key: String,
    pub sort_asc: bool,
    pub graph_scale: String,
    pub theme: String,
    #[serde(default = "default_true")]
    pub start_with_windows: bool,
    #[serde(default)]
    pub quota_daily_gb: f64,
    #[serde(default)]
    pub quota_monthly_gb: f64,
    #[serde(default = "default_alert_pct")]
    pub quota_alert_pct: u32,
    #[serde(default)]
    pub quota_email_enabled: bool,
    #[serde(default)]
    pub smtp_host: String,
    #[serde(default = "default_smtp_port")]
    pub smtp_port: u16,
    #[serde(default)]
    pub smtp_user: String,
    #[serde(default)]
    pub smtp_pass: String,
    #[serde(default)]
    pub smtp_from: String,
    #[serde(default)]
    pub quota_email_to: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mini_mode: "speed".to_string(),
            speed_units: "auto".to_string(),
            time_format: "24h".to_string(),
            cleanup_uninstalled: true,
            cleanup_inactive: false,
            cleanup_threshold_days: 30,
            sort_key: "name".to_string(),
            sort_asc: true,
            graph_scale: "auto".to_string(),
            theme: "light".to_string(),
            start_with_windows: true,
            quota_daily_gb: 0.0,
            quota_monthly_gb: 0.0,
            quota_alert_pct: 80,
            quota_email_enabled: false,
            smtp_host: String::new(),
            smtp_port: 587,
            smtp_user: String::new(),
            smtp_pass: String::new(),
            smtp_from: String::new(),
            quota_email_to: String::new(),
        }
    }
}

pub struct SettingsStore {
    pub data: Settings,
    pub path: PathBuf,
}

pub type SharedSettings = Arc<Mutex<SettingsStore>>;

impl SettingsStore {
    pub fn load(path: PathBuf) -> Self {
        let raw = fs::read_to_string(&path).unwrap_or_default();
        let content = raw.trim_start_matches('\u{feff}');
        let data = if content.trim().is_empty() {
            Settings::default()
        } else {
            serde_json::from_str::<Settings>(content).unwrap_or_default()
        };
        crate::log(&format!(
            "[Settings] loaded (theme={}, mini={}, units={}, autostart={})",
            data.theme, data.mini_mode, data.speed_units, data.start_with_windows
        ));
        Self { data, path }
    }

    pub fn save(&self) -> anyhow::Result<()> {
        use std::io::Write;
        use std::sync::atomic::{AtomicU64, Ordering};

        static TEMP_ID: AtomicU64 = AtomicU64::new(0);
        let id = TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let temp_path = self
            .path
            .with_extension(format!("tmp-{}-{id}", std::process::id()));
        let result = (|| -> anyhow::Result<()> {
            let json = serde_json::to_vec_pretty(&self.data)?;
            let mut file = fs::File::create(&temp_path)?;
            file.write_all(&json)?;
            file.sync_all()?;
            fs::rename(&temp_path, &self.path)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temp_path);
        }
        result
    }

    pub fn set_mini_mode(&mut self, mode: String) -> anyhow::Result<()> {
        let mode = match mode.as_str() {
            "speed" | "totals" | "both" | "graph" => mode,
            _ => "speed".to_string(),
        };
        if self.data.mini_mode == mode {
            return Ok(());
        }
        let previous = std::mem::replace(&mut self.data.mini_mode, mode);
        if let Err(error) = self.save() {
            self.data.mini_mode = previous;
            return Err(error);
        }
        Ok(())
    }
}
