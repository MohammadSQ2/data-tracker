use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Direction {
    In,
    Out,
    Both,
}
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Protocol {
    Any,
    Tcp,
    Udp,
}
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Allow,
    Block,
}
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Logic {
    And,
    Or,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Rule {
    pub id: u64,
    pub name: String,
    pub enabled: bool,
    pub program: Option<String>,
    pub service_name: Option<String>,
    pub direction: Direction,
    pub protocol: Protocol,
    pub local_port_start: Option<u16>,
    pub local_port_end: Option<u16>,
    pub remote_port_start: Option<u16>,
    pub remote_port_end: Option<u16>,
    pub remote_ip: Option<String>,
    pub local_ip: Option<String>,
    pub interface_alias: Option<String>,
    pub action: Action,
    pub logic: Logic,
    pub group: Option<String>,
    pub inherit: bool,
    pub priority: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Group {
    pub name: String,
    pub upload_kbps: Option<u32>,
    pub download_kbps: Option<u32>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Profile {
    pub name: String,
    pub rules: Vec<Rule>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CleanupEvent {
    pub timestamp: i64,
    pub kind: String,
    pub app_name: String,
    pub app_path: String,
    pub reason: String,
}

fn default_profile_name() -> String {
    "Default".to_string()
}

#[derive(Serialize, Deserialize, Clone)]
pub struct RulesFile {
    pub rules: Vec<Rule>,
    pub groups: Vec<Group>,
    pub blocklist_ips: Vec<String>,
    #[serde(default)]
    pub profiles: Vec<Profile>,
    #[serde(default = "default_profile_name")]
    pub active_profile: String,
    #[serde(default)]
    pub cleanup_log: Vec<CleanupEvent>,
}

impl Default for RulesFile {
    fn default() -> Self {
        Self {
            rules: vec![],
            groups: vec![],
            blocklist_ips: vec![],
            profiles: vec![Profile {
                name: "Default".to_string(),
                rules: vec![],
            }],
            active_profile: "Default".to_string(),
            cleanup_log: vec![],
        }
    }
}

pub struct RulesStore {
    pub data: RulesFile,
    pub path: PathBuf,
    next_id: u64,
}

fn atomic_write_json<T: Serialize>(path: &std::path::Path, value: &T) -> anyhow::Result<()> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEMP_ID: AtomicU64 = AtomicU64::new(0);
    let id = TEMP_ID.fetch_add(1, Ordering::Relaxed);
    let temp_path = path.with_extension(format!("tmp-{}-{id}", std::process::id()));
    let result = (|| -> anyhow::Result<()> {
        let json = serde_json::to_vec_pretty(value)?;
        let mut file = fs::File::create(&temp_path)?;
        file.write_all(&json)?;
        file.sync_all()?;
        fs::rename(&temp_path, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    result
}

impl RulesStore {
    pub fn load(path: PathBuf) -> Self {
        crate::log(&format!("[Rules] Looking for rules file at: {:?}", path));
        let raw = fs::read_to_string(&path).unwrap_or_default();
        let content = raw.trim_start_matches('\u{feff}');
        let data = if content.trim().is_empty() {
            RulesFile::default()
        } else {
            match serde_json::from_str::<RulesFile>(content) {
                Ok(d) => {
                    crate::log(&format!("[Rules] Parsed {} rules", d.rules.len()));
                    d
                }
                Err(e) => {
                    crate::log(&format!("[Rules] PARSE ERROR: {e}"));
                    let _ = fs::copy(&path, path.with_extension("json.broken"));
                    RulesFile::default()
                }
            }
        };
        let next_id = data
            .rules
            .iter()
            .map(|r| r.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        Self {
            data,
            path,
            next_id,
        }
    }

    pub fn save(&self) -> anyhow::Result<()> {
        atomic_write_json(&self.path, &self.data)
    }

    pub fn add(&mut self, mut r: Rule) -> anyhow::Result<u64> {
        let id = self.next_id;
        let next_id = id
            .checked_add(1)
            .ok_or_else(|| anyhow::anyhow!("rule ID space exhausted"))?;
        r.id = id;
        self.data.rules.push(r);
        if let Err(error) = self.save() {
            self.data.rules.pop();
            return Err(error);
        }
        self.next_id = next_id;
        Ok(id)
    }
    pub fn delete(&mut self, id: u64) -> anyhow::Result<bool> {
        let Some(index) = self.data.rules.iter().position(|r| r.id == id) else {
            return Ok(false);
        };
        let removed = self.data.rules.remove(index);
        if let Err(error) = self.save() {
            self.data.rules.insert(index, removed);
            return Err(error);
        }
        Ok(true)
    }
    pub fn toggle(&mut self, id: u64, enabled: bool) -> anyhow::Result<bool> {
        let Some(index) = self.data.rules.iter().position(|r| r.id == id) else {
            return Ok(false);
        };
        let previous = self.data.rules[index].enabled;
        self.data.rules[index].enabled = enabled;
        if let Err(error) = self.save() {
            self.data.rules[index].enabled = previous;
            return Err(error);
        }
        Ok(true)
    }
    pub fn add_group(&mut self, g: Group) -> anyhow::Result<()> {
        self.data.groups.push(g);
        if let Err(error) = self.save() {
            self.data.groups.pop();
            return Err(error);
        }
        Ok(())
    }
    pub fn delete_group(&mut self, name: &str) -> anyhow::Result<bool> {
        let previous = std::mem::take(&mut self.data.groups);
        self.data.groups = previous
            .iter()
            .filter(|g| g.name != name)
            .cloned()
            .collect();
        if self.data.groups.len() == previous.len() {
            self.data.groups = previous;
            return Ok(false);
        }
        if let Err(error) = self.save() {
            self.data.groups = previous;
            return Err(error);
        }
        Ok(true)
    }
    pub fn set_blocklist(&mut self, ips: Vec<String>) -> anyhow::Result<()> {
        let previous = std::mem::replace(&mut self.data.blocklist_ips, ips);
        if let Err(error) = self.save() {
            self.data.blocklist_ips = previous;
            return Err(error);
        }
        Ok(())
    }

    pub fn list_profiles(&self) -> Vec<String> {
        let mut names: Vec<String> = self.data.profiles.iter().map(|p| p.name.clone()).collect();
        if !names
            .iter()
            .any(|n| n.eq_ignore_ascii_case(&self.data.active_profile))
        {
            names.push(self.data.active_profile.clone());
        }
        names.sort();
        names
    }

    pub fn save_as_profile(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err("Profile name is required".into());
        }
        if name.len() > 64 || name.chars().any(|c| c.is_control()) {
            return Err(
                "Profile name must be 64 characters or fewer and contain no control characters"
                    .into(),
            );
        }
        if self
            .data
            .profiles
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case(&name))
        {
            return Err(format!("Profile '{}' already exists", name));
        }
        self.data.profiles.push(Profile {
            name,
            rules: self.data.rules.clone(),
        });
        if let Err(error) = self.save() {
            self.data.profiles.pop();
            return Err(format!("failed to save profile: {error}"));
        }
        Ok(())
    }

    pub fn switch_profile(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err("Profile name is required".into());
        }
        if name.len() > 64 || name.chars().any(|c| c.is_control()) {
            return Err(
                "Profile name must be 64 characters or fewer and contain no control characters"
                    .into(),
            );
        }
        if !self
            .data
            .profiles
            .iter()
            .any(|profile| profile.name.eq_ignore_ascii_case(&name))
        {
            return Err(format!("Profile '{}' does not exist", name));
        }
        if name.eq_ignore_ascii_case(&self.data.active_profile) {
            return Ok(());
        }

        // Stage the full profile transition and commit to memory only once the
        // updated file is durably written.
        let original_data = self.data.clone();
        let original_next_id = self.next_id;
        let current = self.data.active_profile.clone();
        if let Some(p) = self
            .data
            .profiles
            .iter_mut()
            .find(|p| p.name.eq_ignore_ascii_case(&current))
        {
            p.rules = self.data.rules.clone();
        } else {
            self.data.profiles.push(Profile {
                name: current,
                rules: self.data.rules.clone(),
            });
        }

        // Load target
        if let Some(p) = self
            .data
            .profiles
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(&name))
        {
            self.data.rules = p.rules.clone();
            self.data.active_profile = p.name.clone();
        } else {
            self.data.profiles.push(Profile {
                name: name.clone(),
                rules: vec![],
            });
            self.data.rules.clear();
            self.data.active_profile = name;
        }

        // IDs remain profile-local, but recover the next ID without overflow.
        self.next_id = self
            .data
            .rules
            .iter()
            .map(|r| r.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        if let Err(error) = self.save() {
            self.data = original_data;
            self.next_id = original_next_id;
            return Err(format!("failed to save profile switch: {error}"));
        }
        Ok(())
    }

    /// Deletes a profile. Deleting the active profile falls back to the
    /// Default profile (or any remaining one) and restores its rules.
    pub fn delete_profile(&mut self, name: &str) -> anyhow::Result<bool> {
        let previous = self.data.clone();
        let previous_next_id = self.next_id;

        let is_active = name.eq_ignore_ascii_case(&self.data.active_profile);
        let remaining: Vec<Profile> = self
            .data
            .profiles
            .iter()
            .filter(|p| !p.name.eq_ignore_ascii_case(name))
            .cloned()
            .collect();
        if remaining.len() == self.data.profiles.len() || remaining.is_empty() {
            return Ok(false);
        }
        self.data.profiles = remaining;

        if is_active {
            let fallback = self
                .data
                .profiles
                .iter()
                .find(|p| p.name.eq_ignore_ascii_case("Default"))
                .or_else(|| self.data.profiles.first())
                .cloned();
            let Some(p) = fallback else {
                self.data = previous;
                return Ok(false);
            };
            self.data.rules = p.rules.clone();
            self.data.active_profile = p.name.clone();
            self.next_id = self
                .data
                .rules
                .iter()
                .map(|r| r.id)
                .max()
                .unwrap_or(0)
                .saturating_add(1);
        }

        if let Err(error) = self.save() {
            self.data = previous;
            self.next_id = previous_next_id;
            return Err(error);
        }
        Ok(true)
    }

    pub fn log_cleanup(&mut self, events: Vec<CleanupEvent>) -> anyhow::Result<()> {
        if events.is_empty() {
            return Ok(());
        }
        let previous = self.data.cleanup_log.clone();
        self.data.cleanup_log.extend(events);
        if self.data.cleanup_log.len() > 200 {
            let extra = self.data.cleanup_log.len() - 200;
            self.data.cleanup_log.drain(0..extra);
        }
        if let Err(error) = self.save() {
            self.data.cleanup_log = previous;
            return Err(error);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Profile, Rule, RulesFile, RulesStore};
    use std::path::PathBuf;

    fn empty_rule(id: u64) -> Rule {
        Rule {
            id,
            name: format!("rule-{id}"),
            enabled: false,
            program: None,
            service_name: None,
            direction: super::Direction::Both,
            protocol: super::Protocol::Any,
            local_port_start: None,
            local_port_end: None,
            remote_port_start: None,
            remote_port_end: None,
            remote_ip: None,
            local_ip: None,
            interface_alias: None,
            action: super::Action::Allow,
            logic: super::Logic::And,
            group: None,
            inherit: false,
            priority: 0,
        }
    }

    #[test]
    fn save_failures_roll_back_rule_mutations() {
        let invalid_path =
            std::env::temp_dir().join(format!("glasswire-test-dir-{}", std::process::id()));
        std::fs::create_dir_all(&invalid_path).unwrap();
        std::fs::write(invalid_path.join("rules.json"), "preserve-me").unwrap();
        let mut store = RulesStore {
            data: RulesFile::default(),
            path: invalid_path.clone(),
            next_id: 1,
        };
        let error = store.add(empty_rule(0)).unwrap_err();
        assert!(!error.to_string().is_empty());
        assert!(store.data.rules.is_empty());
        assert_eq!(store.next_id, 1);

        let mut store = RulesStore {
            data: RulesFile {
                rules: vec![empty_rule(1)],
                ..RulesFile::default()
            },
            path: invalid_path.clone(),
            next_id: 2,
        };
        assert!(store.toggle(1, true).is_err());
        assert!(!store.data.rules[0].enabled);
        assert!(store.delete(1).is_err());
        assert_eq!(store.data.rules.len(), 1);
        assert!(store
            .add_group(super::Group {
                name: "test".into(),
                upload_kbps: None,
                download_kbps: None
            })
            .is_err());
        assert!(store.data.groups.is_empty());
        assert!(store.delete_group("missing").is_ok());
        assert!(store.set_blocklist(vec!["192.0.2.1".into()]).is_err());
        assert!(store.data.blocklist_ips.is_empty());
        assert!(store.save_as_profile("Work").is_err());
        assert!(store.data.profiles.iter().all(|p| p.name != "Work"));
        assert!(store
            .log_cleanup(vec![super::CleanupEvent {
                timestamp: 0,
                kind: "test".into(),
                app_name: "test".into(),
                app_path: "test".into(),
                reason: "test".into()
            }])
            .is_err());
        assert!(store.data.cleanup_log.is_empty());
        assert_eq!(store.delete_profile("Default").unwrap(), false);
        assert_eq!(store.delete_profile("missing").unwrap(), false);
        store.data.profiles.push(super::Profile {
            name: "Work".into(),
            rules: vec![],
        });
        assert!(store.delete_profile("Work").is_err());
        assert_eq!(store.data.profiles.len(), 2);
        assert!(store.save_as_profile("x".repeat(65).as_str()).is_err());
        assert!(store.save_as_profile("bad\nname").is_err());
        assert!(store.switch_profile(" ").is_err());
        assert!(store.switch_profile("missing").is_err());
        assert_eq!(
            std::fs::read_to_string(invalid_path.join("rules.json")).unwrap(),
            "preserve-me"
        );
        std::fs::remove_dir_all(invalid_path).unwrap();
    }

    #[test]
    fn missing_rules_file_loads_default_without_writing_it() {
        let missing_path =
            std::env::temp_dir().join(format!("missing-rules-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&missing_path);
        let store = RulesStore::load(missing_path.clone());
        assert!(store.data.rules.is_empty());
        assert!(!missing_path.exists());
    }

    #[test]
    fn failed_profile_save_keeps_active_profile_and_rules_unchanged() {
        let original = empty_rule(17);
        let data = RulesFile {
            rules: vec![original.clone()],
            groups: vec![],
            blocklist_ips: vec![],
            profiles: vec![
                Profile {
                    name: "Default".into(),
                    rules: vec![original.clone()],
                },
                Profile {
                    name: "Work".into(),
                    rules: vec![empty_rule(4)],
                },
            ],
            active_profile: "Default".into(),
            cleanup_log: vec![],
        };
        let mut store = RulesStore {
            data,
            path: PathBuf::from("."),
            next_id: 18,
        };
        assert!(store.switch_profile("Work").is_err());
        assert_eq!(store.data.active_profile, "Default");
        assert_eq!(store.data.rules[0].id, 17);
        assert_eq!(store.next_id, 18);
    }
}

pub fn expand_program_paths(pattern: Option<&str>) -> Vec<String> {
    let Some(pat) = pattern else {
        return vec![];
    };
    if !pat.contains('*') && !pat.contains('?') {
        return vec![pat.to_string()];
    }
    let path = std::path::Path::new(pat);
    let dir = path.parent().unwrap_or_else(|| std::path::Path::new("."));
    let name_pat = path.file_name().and_then(|s| s.to_str()).unwrap_or("*");
    let mut result = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            if let Some(n) = e.file_name().to_str() {
                if wildcard_match(n, name_pat) {
                    result.push(e.path().to_string_lossy().into_owned());
                }
            }
        }
    }
    if result.is_empty() {
        vec![pat.to_string()]
    } else {
        result
    }
}

fn wildcard_match(name: &str, pattern: &str) -> bool {
    let n: Vec<char> = name.chars().collect();
    let p: Vec<char> = pattern.chars().collect();
    let mut ni = 0;
    let mut pi = 0;
    let mut star_idx = None;
    let mut match_idx = 0;
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            ni += 1;
            pi += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_idx = Some(pi);
            match_idx = ni;
            pi += 1;
        } else if let Some(si) = star_idx {
            pi = si + 1;
            match_idx += 1;
            ni = match_idx;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}
