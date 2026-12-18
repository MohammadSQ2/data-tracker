use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct BlockedEntry {
    pub path: String,
    pub inbound: Option<String>,
    pub outbound: Option<String>,
    #[serde(default)]
    pub last_seen: i64,
}

#[derive(Serialize, Deserialize, Default)]
pub struct BlockedFile {
    pub paths: HashMap<String, BlockedEntry>,
}

pub struct BlockedStore {
    pub data: BlockedFile,
    pub path: PathBuf,
}

pub type SharedBlocked = Arc<Mutex<BlockedStore>>;

impl BlockedStore {
    pub fn load(path: PathBuf) -> Self {
        let raw = fs::read_to_string(&path).unwrap_or_default();
        let content = raw.trim_start_matches('\u{feff}');
        let data = if content.trim().is_empty() {
            BlockedFile::default()
        } else {
            serde_json::from_str::<BlockedFile>(content).unwrap_or_default()
        };
        crate::log(&format!(
            "[Blocked] loaded {} persistent blocks",
            data.paths.len()
        ));
        Self { data, path }
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(&self.data) {
            let _ = fs::write(&self.path, json);
        }
    }

    pub fn set_inbound(&mut self, exe_path: &str, rule: Option<String>) {
        let key = exe_path.to_lowercase();
        match rule {
            Some(name) => {
                let entry = self.data.paths.entry(key).or_insert_with(|| BlockedEntry {
                    path: exe_path.to_string(),
                    inbound: None,
                    outbound: None,
                    last_seen: 0,
                });
                entry.inbound = Some(name);
            }
            None => {
                let remove = if let Some(e) = self.data.paths.get_mut(&key) {
                    e.inbound = None;
                    e.inbound.is_none() && e.outbound.is_none()
                } else {
                    false
                };
                if remove {
                    self.data.paths.remove(&key);
                }
            }
        }
        self.save();
    }

    pub fn set_outbound(&mut self, exe_path: &str, rule: Option<String>) {
        let key = exe_path.to_lowercase();
        match rule {
            Some(name) => {
                let entry = self.data.paths.entry(key).or_insert_with(|| BlockedEntry {
                    path: exe_path.to_string(),
                    inbound: None,
                    outbound: None,
                    last_seen: 0,
                });
                entry.outbound = Some(name);
            }
            None => {
                let remove = if let Some(e) = self.data.paths.get_mut(&key) {
                    e.outbound = None;
                    e.inbound.is_none() && e.outbound.is_none()
                } else {
                    false
                };
                if remove {
                    self.data.paths.remove(&key);
                }
            }
        }
        self.save();
    }

    pub fn lookup(&self, exe_path: &str) -> Option<BlockedEntry> {
        self.data.paths.get(&exe_path.to_lowercase()).cloned()
    }
}
