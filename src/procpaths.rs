use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Serialize, Deserialize, Default)]
pub struct ProcPathFile {
    /// lowercase process name -> absolute exe path
    pub map: HashMap<String, String>,
}

pub struct ProcPathStore {
    pub data: ProcPathFile,
    pub path: PathBuf,
}

pub type SharedProcPaths = Arc<Mutex<ProcPathStore>>;

impl ProcPathStore {
    pub fn load(path: PathBuf) -> Self {
        let raw = fs::read_to_string(&path).unwrap_or_default();
        let content = raw.trim_start_matches('\u{feff}');
        let data = if content.trim().is_empty() {
            ProcPathFile::default()
        } else {
            serde_json::from_str::<ProcPathFile>(content).unwrap_or_default()
        };
        crate::log(&format!("[ProcPaths] loaded {} entries", data.map.len()));
        Self { data, path }
    }

    fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(&self.data) {
            let _ = fs::write(&self.path, json);
        }
    }

    pub fn remember(&mut self, name: &str, exe_path: &str) {
        if name.is_empty() || exe_path.is_empty() {
            return;
        }
        let key = name.to_lowercase();
        if self.data.map.get(&key).map(|p| p.as_str()) != Some(exe_path) {
            self.data.map.insert(key, exe_path.to_string());
            self.save();
        }
    }

    pub fn lookup(&self, name: &str) -> Option<&String> {
        self.data.map.get(&name.to_lowercase())
    }
}
