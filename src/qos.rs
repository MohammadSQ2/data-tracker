use crate::state::SharedState;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const CREATE_NO_WINDOW: u32 = 0x08000000;
const MAX_LIMIT_KBPS: u64 = 10_000_000;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct QosEntry {
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub name: String,
    /// Upload (egress) throttle in KB/s; 0 = unlimited.
    #[serde(default)]
    pub upload_limit_kbps: u64,
    /// "normal" | "high" | "low"
    #[serde(default)]
    pub priority: String,
}

impl QosEntry {
    pub fn normalized_priority(&self) -> &str {
        match self.priority.as_str() {
            "high" => "high",
            "low" => "low",
            _ => "normal",
        }
    }
    pub fn is_active(&self) -> bool {
        self.upload_limit_kbps > 0 || self.normalized_priority() != "normal"
    }
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct QosFile {
    #[serde(default)]
    pub apps: HashMap<String, QosEntry>,
}

pub struct QosStore {
    pub data: QosFile,
    pub path: PathBuf,
}

pub type SharedQos = Arc<Mutex<QosStore>>;

impl QosStore {
    pub fn load(path: PathBuf) -> Self {
        let raw = fs::read_to_string(&path).unwrap_or_default();
        let content = raw.trim_start_matches('\u{feff}');
        let data = if content.trim().is_empty() {
            QosFile::default()
        } else {
            serde_json::from_str::<QosFile>(content).unwrap_or_default()
        };
        crate::log(&format!(
            "[QoS] loaded {} app rule(s)",
            data.apps.len()
        ));
        Self { data, path }
    }

    pub fn save(&self) -> anyhow::Result<()> {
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

    pub fn get(&self, path: &str) -> Option<QosEntry> {
        self.data.apps.get(&path.to_lowercase()).cloned()
    }
}

pub fn clamp_limit(kbps: u64) -> u64 {
    kbps.min(MAX_LIMIT_KBPS)
}

/// Stable Windows QoS policy name derived from the executable path.
pub fn policy_name(path_lower: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in path_lower.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("GWRS-QOS-{:08x}", (h & 0xffff_ffff) as u32)
}

fn dscp_for(priority: &str) -> Option<i64> {
    match priority {
        "high" => Some(46), // EF - Expedited Forwarding
        "low" => Some(8),   // CS1 - lower effort
        _ => None,
    }
}

/// Escape a value for use inside a PowerShell single-quoted string.
fn ps_single(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        if c == '\r' || c == '\n' || c == '\0' {
            continue;
        }
        if c == '\'' {
            out.push_str("''");
        } else {
            out.push(c);
        }
    }
    out
}

fn create_stmt(entry: &QosEntry) -> Option<String> {
    if !entry.is_active() || entry.path.trim().is_empty() {
        return None;
    }
    let mut cmd = format!(
        "New-NetQosPolicy -Name '{}' -AppPathNameMatchCondition '{}'",
        policy_name(&entry.path.to_lowercase()),
        ps_single(&entry.path)
    );
    if entry.upload_limit_kbps > 0 {
        let bps = clamp_limit(entry.upload_limit_kbps).saturating_mul(8192);
        cmd.push_str(&format!(" -ThrottleRateActionBitsPerSecond {}", bps));
    }
    if let Some(dscp) = dscp_for(entry.normalized_priority()) {
        cmd.push_str(&format!(" -DSCPAction {}", dscp));
    }
    cmd.push_str(" -PolicyStore ActiveStore -Confirm:$false -ErrorAction Stop");
    Some(cmd)
}

/// Removes the old policy for this app and creates the new one (if active).
pub fn apply_script(entry: &QosEntry) -> String {
    let mut script = String::from("$ConfirmPreference = 'None'\n");
    script.push_str(&format!(
        "Remove-NetQosPolicy -Name '{}' -PolicyStore ActiveStore -Confirm:$false -ErrorAction SilentlyContinue\n",
        policy_name(&entry.path.to_lowercase())
    ));
    if let Some(stmt) = create_stmt(entry) {
        script.push_str(&stmt);
        script.push('\n');
    }
    script
}

/// Drops every policy Data Tracker owns and recreates the persisted ones
/// (ActiveStore policies do not survive a reboot, and may be stale after a crash).
pub fn apply_all_script(entries: &[QosEntry]) -> String {
    let mut script = String::from("$ConfirmPreference = 'None'\n");
    script.push_str("Get-NetQosPolicy -PolicyStore ActiveStore -ErrorAction SilentlyContinue | Where-Object { $_.Name -like 'gwrs-qos-*' } | Remove-NetQosPolicy -Confirm:$false -ErrorAction SilentlyContinue\n");
    for entry in entries {
        if let Some(stmt) = create_stmt(entry) {
            script.push_str(&stmt);
            script.push('\n');
        }
    }
    script
}

pub fn run_ps(script: &str) -> Result<(), String> {
    let out = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("failed to start PowerShell: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        let msg = err.trim();
        Err(if msg.is_empty() {
            "Windows QoS command failed".to_string()
        } else {
            msg.chars().take(400).collect()
        })
    }
}

/// Applies a CPU priority class to a live process. "normal" restores it.
pub fn set_process_priority(pid: u32, priority: &str) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, SetPriorityClass, ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS,
        NORMAL_PRIORITY_CLASS, PROCESS_SET_INFORMATION,
    };
    if pid == 0 {
        return false;
    }
    let class = match priority {
        "high" => ABOVE_NORMAL_PRIORITY_CLASS,
        "low" => BELOW_NORMAL_PRIORITY_CLASS,
        _ => NORMAL_PRIORITY_CLASS,
    };
    unsafe {
        let h = OpenProcess(PROCESS_SET_INFORMATION, 0, pid);
        if h == 0 {
            return false;
        }
        let ok = SetPriorityClass(h, class) != 0;
        CloseHandle(h);
        ok
    }
}

/// Keeps process priority classes in sync with the persisted rules, including
/// for processes started after the rule was saved.
pub fn spawn_priority_worker(shared: SharedState, qos: SharedQos) {
    std::thread::spawn(move || {
        let mut applied: HashMap<u32, String> = HashMap::new();
        loop {
            std::thread::sleep(Duration::from_secs(3));
            let prio_by_path: HashMap<String, String> = {
                let q = qos.lock().unwrap_or_else(|e| e.into_inner());
                q.data
                    .apps
                    .iter()
                    .filter(|(_, e)| e.priority == "high" || e.priority == "low")
                    .map(|(k, e)| (k.clone(), e.priority.clone()))
                    .collect()
            };
            let procs: Vec<(u32, Option<String>)> = {
                let st = shared.lock().unwrap_or_else(|e| e.into_inner());
                st.processes
                    .values()
                    .map(|p| (p.pid, p.path.clone()))
                    .collect()
            };
            let live: HashSet<u32> = procs.iter().map(|(p, _)| *p).collect();
            applied.retain(|pid, _| live.contains(pid));

            for (pid, path) in &procs {
                if *pid == 0 {
                    continue;
                }
                let desired = path
                    .as_ref()
                    .map(|pa| pa.to_lowercase())
                    .and_then(|k| prio_by_path.get(&k).cloned());
                let previous = applied.get(pid).cloned();
                match (desired, previous) {
                    (Some(level), Some(prev)) if level == prev => {}
                    (Some(level), _) => {
                        if set_process_priority(*pid, &level) {
                            applied.insert(*pid, level);
                        }
                    }
                    (None, Some(_)) => {
                        set_process_priority(*pid, "normal");
                        applied.remove(pid);
                    }
                    (None, None) => {}
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_name_is_stable_and_unique() {
        let a = policy_name("c:\\windows\\system32\\curl.exe");
        let b = policy_name("c:\\windows\\system32\\curl.exe");
        let c = policy_name("c:\\windows\\system32\\wget.exe");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a.starts_with("GWRS-QOS-"));
        assert_eq!(a.len(), "GWRS-QOS-".len() + 8);
    }

    #[test]
    fn apply_script_builds_throttle_and_dscp() {
        let e = QosEntry {
            path: "C:\\Tools\\app's.exe".into(),
            name: "app's.exe".into(),
            upload_limit_kbps: 100,
            priority: "high".into(),
        };
        let s = apply_script(&e);
        assert!(s.contains("-ThrottleRateActionBitsPerSecond 819200"));
        assert!(s.contains("-DSCPAction 46"));
        assert!(s.contains("'C:\\Tools\\app''s.exe'"));
        assert!(s.contains("-PolicyStore ActiveStore -Confirm:$false"));
        assert!(s.contains("Remove-NetQosPolicy -Name 'GWRS-QOS-"));
    }

    #[test]
    fn normal_priority_without_limit_only_removes() {
        let e = QosEntry {
            path: "C:\\a.exe".into(),
            name: "a.exe".into(),
            upload_limit_kbps: 0,
            priority: "normal".into(),
        };
        let s = apply_script(&e);
        assert!(s.contains("Remove-NetQosPolicy"));
        assert!(!s.contains("New-NetQosPolicy"));
        assert!(!e.is_active());
    }

    #[test]
    fn apply_all_clears_stale_then_recreates() {
        let entries = vec![QosEntry {
            path: "C:\\b.exe".into(),
            name: "b.exe".into(),
            upload_limit_kbps: 0,
            priority: "low".into(),
        }];
        let s = apply_all_script(&entries);
        assert!(s.contains("gwrs-qos-*"));
        assert!(s.contains("-DSCPAction 8"));
        assert!(!s.contains("ThrottleRate"));
    }
}
