use crate::blocked::SharedBlocked;
use crate::network::DeviceInfo;
use crate::procinfo;
use crate::procpaths::SharedProcPaths;
use crate::qos::{self, QosEntry, SharedQos};
use crate::quota;
use crate::rules::{Action, CleanupEvent, Direction, Group, Logic, Protocol, Rule, RulesStore};
use crate::settings::{Settings, SharedSettings};
use crate::state::{Period, SharedState};
use crate::storage;
use crate::{firewall, icons, log};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use sysinfo::System;
use tauri::State;

static GS_COUNTER: AtomicU64 = AtomicU64::new(0);
pub type RulesState = Arc<StdMutex<RulesStore>>;

#[derive(Serialize)]
pub struct ProcessDto {
    pub pid: u32,
    pub name: String,
    pub path: Option<String>,
    pub rate_in: f64,
    pub rate_out: f64,
    pub total_in: u64,
    pub total_out: u64,
    pub period_in: u64,
    pub period_out: u64,
    pub blocked_in: bool,
    pub blocked_out: bool,
    pub icon_b64: Option<String>,
    pub qos_limit_kbps: u64,
    pub qos_priority: String,
}

#[derive(Serialize)]
pub struct SystemTotalsDto {
    pub today_in: u64,
    pub today_out: u64,
    pub month_in: u64,
    pub month_out: u64,
    pub all_in: u64,
    pub all_out: u64,
}

#[derive(Serialize)]
pub struct GraphEventDto {
    pub time: f64,
    pub kind: String,
    pub label: String,
}

#[derive(Serialize)]
pub struct Snapshot {
    pub processes: Vec<ProcessDto>,
    pub down_rate: f64,
    pub up_rate: f64,
    pub total_in: u64,
    pub total_out: u64,
    pub wan_in: u64,
    pub wan_out: u64,
    pub lan_in: u64,
    pub lan_out: u64,
    pub current_ssid: String,
    pub period: String,
    pub bandwidth: Vec<[f64; 2]>,
    pub bandwidth_up: Vec<[f64; 2]>,
    pub captured_packets: u64,
    pub captured_bytes: u64,
    pub dropped_packets: u64,
    pub pid_ok: u64,
    pub pid_fail: u64,
    pub system_totals: SystemTotalsDto,
    pub events: Vec<GraphEventDto>,
}

#[derive(Serialize)]
pub struct ProcessDetail {
    pub pid: u32,
    pub name: String,
    pub path: Option<String>,
    pub icon_b64: Option<String>,
    pub today_in: u64,
    pub today_out: u64,
    pub week_in: u64,
    pub week_out: u64,
    pub month_in: u64,
    pub month_out: u64,
    pub all_in: u64,
    pub all_out: u64,
    pub hourly: Vec<[f64; 3]>,
}

#[derive(Serialize)]
pub struct HistoryEntry {
    pub period: String,
    pub process_name: String,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub icon_b64: Option<String>,
}

#[derive(Serialize)]
pub struct QuickBlockDto {
    pub path: String,
    pub filename: String,
    pub inbound: Option<String>,
    pub outbound: Option<String>,
    pub icon_b64: Option<String>,
}

#[derive(Serialize)]
pub struct ProcessPickerEntry {
    pub pid: u32,
    pub name: String,
    pub path: Option<String>,
    pub icon_b64: Option<String>,
    pub has_network_activity: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct RuleDto {
    pub id: u64,
    pub name: String,
    pub enabled: bool,
    pub program: Option<String>,
    pub service_name: Option<String>,
    pub direction: String,
    pub protocol: String,
    pub local_port_start: Option<u16>,
    pub local_port_end: Option<u16>,
    pub remote_port_start: Option<u16>,
    pub remote_port_end: Option<u16>,
    pub remote_ip: Option<String>,
    pub local_ip: Option<String>,
    pub interface_alias: Option<String>,
    pub action: String,
    pub logic: String,
    pub group: Option<String>,
    pub inherit: bool,
    pub priority: u32,
}

#[derive(Serialize)]
pub struct GroupDto {
    pub name: String,
    pub upload_kbps: Option<u32>,
    pub download_kbps: Option<u32>,
}

#[derive(Serialize)]
pub struct MiniData {
    pub mode: String,
    pub down_rate: f64,
    pub up_rate: f64,
    pub today_in: u64,
    pub today_out: u64,
    pub history: Vec<[f64; 2]>,
    pub history_up: Vec<[f64; 2]>,
    pub theme: String,
}

#[derive(Serialize)]
pub struct ProtectApp {
    pub pid: u32,
    pub name: String,
    pub path: Option<String>,
    pub traffic_in: u64,
    pub traffic_out: u64,
    pub blocked_in: bool,
    pub blocked_out: bool,
    pub is_active: bool,
    pub last_seen: i64,
    pub version: Option<String>,
    pub services: Vec<String>,
    pub ports: Vec<(u16, String)>,
    pub icon_b64: Option<String>,
    pub warning: Option<String>,
}

#[derive(Serialize)]
pub struct ProtectAppsResponse {
    pub apps: Vec<ProtectApp>,
    pub active_profile: String,
    pub block_all: bool,
}

#[derive(Serialize)]
pub struct CleanupLogEntry {
    pub timestamp: i64,
    pub kind: String,
    pub app_name: String,
    pub app_path: String,
    pub reason: String,
}

#[derive(Serialize)]
pub struct FirewallRuleDto {
    pub display_name: String,
    pub program: Option<String>,
    pub app_name: Option<String>,
    pub direction: String,
    pub action: String,
    pub enabled: bool,
    pub category: String,
    pub icon_b64: Option<String>,
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn rule_to_dto(r: &Rule) -> RuleDto {
    RuleDto {
        id: r.id,
        name: r.name.clone(),
        enabled: r.enabled,
        program: r.program.clone(),
        service_name: r.service_name.clone(),
        direction: format!("{:?}", r.direction).to_lowercase(),
        protocol: format!("{:?}", r.protocol).to_lowercase(),
        local_port_start: r.local_port_start,
        local_port_end: r.local_port_end,
        remote_port_start: r.remote_port_start,
        remote_port_end: r.remote_port_end,
        remote_ip: r.remote_ip.clone(),
        local_ip: r.local_ip.clone(),
        interface_alias: r.interface_alias.clone(),
        action: format!("{:?}", r.action).to_lowercase(),
        logic: format!("{:?}", r.logic).to_lowercase(),
        group: r.group.clone(),
        inherit: r.inherit,
        priority: r.priority,
    }
}

fn build_name_to_path(
    shared: &State<'_, SharedState>,
    blocked: &State<'_, SharedBlocked>,
    procpaths: &State<'_, SharedProcPaths>,
) -> HashMap<String, String> {
    let mut name_to_path: HashMap<String, String> = HashMap::new();
    {
        let st = shared.lock().unwrap_or_else(|e| e.into_inner());
        for p in st.processes.values() {
            if let Some(path) = &p.path {
                name_to_path.insert(p.name.to_lowercase(), path.clone());
            }
        }
    }
    {
        let pp = procpaths.lock().unwrap_or_else(|e| e.into_inner());
        for (k, v) in &pp.data.map {
            name_to_path.entry(k.clone()).or_insert(v.clone());
        }
    }
    {
        let b = blocked.lock().unwrap_or_else(|e| e.into_inner());
        for entry in b.data.paths.values() {
            if let Some(fname) = std::path::Path::new(&entry.path).file_name() {
                name_to_path
                    .entry(fname.to_string_lossy().to_lowercase())
                    .or_insert(entry.path.clone());
            }
        }
    }
    name_to_path
}

#[tauri::command]
pub fn get_state(
    shared: State<'_, SharedState>,
    ssid: State<'_, crate::network::SharedSsid>,
    blocked: State<'_, SharedBlocked>,
    procpaths: State<'_, SharedProcPaths>,
    qos: State<'_, SharedQos>,
) -> Snapshot {
    let n = GS_COUNTER.fetch_add(1, Ordering::Relaxed);
    if n < 3 {
        log(&format!("[get_state] call #{}", n));
    }

    // Snapshot the SSID before taking the main state lock so the two mutexes
    // are never held at the same time.
    let current_ssid = ssid
        .lock()
        .map(|s| s.clone())
        .unwrap_or_else(|_| "Unknown".to_string());

    let qos_snapshot: HashMap<String, (u64, String)> = {
        let q = qos.lock().unwrap_or_else(|e| e.into_inner());
        q.data
            .apps
            .iter()
            .map(|(k, e)| (k.clone(), (e.upload_limit_kbps, e.normalized_priority().to_string())))
            .collect()
    };
    let qos_for = |path: &Option<String>| -> (u64, String) {
        path.as_ref()
            .and_then(|pa| qos_snapshot.get(&pa.to_lowercase()).cloned())
            .unwrap_or((0, "normal".to_string()))
    };

    let name_to_path = build_name_to_path(&shared, &blocked, &procpaths);

    let st = shared.lock().unwrap_or_else(|e| e.into_inner());
    let period = st.selected_period;

    let mut live_names: HashSet<String> = HashSet::new();
    let mut processes: Vec<ProcessDto> = st
        .processes
        .values()
        .map(|p| {
            let key = p.name.to_lowercase();
            if !p.name.is_empty() {
                live_names.insert(key.clone());
            }
            // Period totals are stored per app name so traffic from before
            // this launch (and from earlier pids of the same app) is included.
            let (pi, po) = st
                .period_by_name
                .get(&key)
                .map(|a| (a.bytes_in, a.bytes_out))
                .unwrap_or((0, 0));
            let (qos_limit_kbps, qos_priority) = qos_for(&p.path);
            ProcessDto {
                pid: p.pid,
                name: p.name.clone(),
                path: p.path.clone(),
                rate_in: p.rate_in,
                rate_out: p.rate_out,
                total_in: p.total_bytes_in,
                total_out: p.total_bytes_out,
                period_in: pi,
                period_out: po,
                blocked_in: p.blocked_in,
                blocked_out: p.blocked_out,
                icon_b64: icons::get_cached(p.pid),
                qos_limit_kbps,
                qos_priority,
            }
        })
        .collect();

    // Apps that transferred data in the selected period but have no live
    // process right now (not started yet since launch, or already exited).
    // They are listed with pid 0 and their historical period totals.
    for (key, a) in &st.period_by_name {
        if live_names.contains(key) || a.name.starts_with("PID:") {
            continue;
        }
        let path = name_to_path.get(key).cloned();
        let icon_b64 = path.as_ref().and_then(|pa| {
            icons::request_icon_for_path(pa.clone());
            icons::get_cached_for_path(pa)
        });
        let (qos_limit_kbps, qos_priority) = qos_for(&path);
        processes.push(ProcessDto {
            pid: 0,
            name: a.name.clone(),
            path,
            rate_in: 0.0,
            rate_out: 0.0,
            total_in: 0,
            total_out: 0,
            period_in: a.bytes_in,
            period_out: a.bytes_out,
            blocked_in: false,
            blocked_out: false,
            icon_b64,
            qos_limit_kbps,
            qos_priority,
        });
    }

    processes.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));

    let sys = st.sys_totals;

    Snapshot {
        processes,
        down_rate: st.current_down_rate,
        up_rate: st.current_up_rate,
        total_in: st.total_bytes_in,
        total_out: st.total_bytes_out,
        wan_in: st.wan_bytes_in,
        wan_out: st.wan_bytes_out,
        lan_in: st.lan_bytes_in,
        lan_out: st.lan_bytes_out,
        current_ssid,
        period: period.as_str().to_string(),
        bandwidth: st
            .bandwidth_history
            .iter()
            .map(|s| [s.time, s.down])
            .collect(),
        bandwidth_up: st
            .bandwidth_history
            .iter()
            .map(|s| [s.time, s.up])
            .collect(),
        captured_packets: st.diag.captured_packets,
        captured_bytes: st.diag.captured_bytes,
        dropped_packets: st.diag.dropped_packets,
        pid_ok: st.diag.pid_ok,
        pid_fail: st.diag.pid_fail,
        system_totals: SystemTotalsDto {
            today_in: sys.today_in,
            today_out: sys.today_out,
            month_in: sys.month_in,
            month_out: sys.month_out,
            all_in: sys.all_in,
            all_out: sys.all_out,
        },
        events: st
            .events
            .iter()
            .map(|e| GraphEventDto {
                time: e.time,
                kind: e.kind.clone(),
                label: e.label.clone(),
            })
            .collect(),
    }
}

#[tauri::command]
pub fn set_period(shared: State<'_, SharedState>, period: String) {
    shared
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .selected_period = Period::from_str(&period);
}

#[tauri::command]
pub fn get_history(
    shared: State<'_, SharedState>,
    blocked: State<'_, SharedBlocked>,
    procpaths: State<'_, SharedProcPaths>,
    kind: String,
    limit: u32,
) -> Vec<HistoryEntry> {
    let Ok(conn) = Connection::open("traffic.db") else {
        return vec![];
    };
    let _ = conn.busy_timeout(Duration::from_millis(500));
    let date_format = match kind.as_str() {
        "monthly" => "%Y-%m",
        "yearly" => "%Y",
        _ => "%Y-%m-%d",
    };

    let name_to_path = build_name_to_path(&shared, &blocked, &procpaths);

    let sql = format!(
        "SELECT strftime('{}', timestamp, 'unixepoch', 'localtime') AS d,
                process_name, COALESCE(SUM(bytes_in),0), COALESCE(SUM(bytes_out),0)
         FROM traffic
         WHERE process_name NOT LIKE 'PID:%'
         GROUP BY d, process_name
         ORDER BY d DESC, (SUM(bytes_in) + SUM(bytes_out)) DESC
         LIMIT ?1",
        date_format
    );

    let Ok(mut stmt) = conn.prepare(&sql) else {
        return vec![];
    };
    let rows = stmt.query_map([limit], |row| {
        Ok(HistoryEntry {
            period: row.get::<_, String>(0)?,
            process_name: row.get::<_, String>(1)?,
            bytes_in: row.get::<_, i64>(2)? as u64,
            bytes_out: row.get::<_, i64>(3)? as u64,
            icon_b64: None,
        })
    });
    let mut entries: Vec<HistoryEntry> = rows
        .map(|r| r.filter_map(|x| x.ok()).collect())
        .unwrap_or_default();

    for e in &mut entries {
        if let Some(path) = name_to_path.get(&e.process_name.to_lowercase()) {
            icons::request_icon_for_path(path.clone());
            e.icon_b64 = icons::get_cached_for_path(path);
        }
    }
    entries
}

#[tauri::command]
pub fn get_history_day(
    shared: State<'_, SharedState>,
    blocked: State<'_, SharedBlocked>,
    procpaths: State<'_, SharedProcPaths>,
    date: String,
) -> Vec<HistoryEntry> {
    let Ok(conn) = Connection::open("traffic.db") else {
        return vec![];
    };
    let _ = conn.busy_timeout(Duration::from_secs(3));
    let name_to_path = build_name_to_path(&shared, &blocked, &procpaths);
    let Some((start, end)) = storage::day_epoch_range(&conn, &date) else {
        return vec![];
    };

    let sql = "SELECT process_name, COALESCE(SUM(bytes_in),0), COALESCE(SUM(bytes_out),0)
         FROM traffic 
         WHERE process_name NOT LIKE 'PID:%'
           AND timestamp >= ?1 AND timestamp < ?2
         GROUP BY process_name 
         ORDER BY (SUM(bytes_in) + SUM(bytes_out)) DESC";

    let Ok(mut stmt) = conn.prepare(sql) else {
        return vec![];
    };
    let rows = stmt.query_map(rusqlite::params![start, end], |row| {
        Ok(HistoryEntry {
            period: "".to_string(),
            process_name: row.get::<_, String>(0)?,
            bytes_in: row.get::<_, i64>(1)? as u64,
            bytes_out: row.get::<_, i64>(2)? as u64,
            icon_b64: None,
        })
    });
    let mut entries: Vec<HistoryEntry> = rows
        .map(|r| r.filter_map(|x| x.ok()).collect())
        .unwrap_or_default();

    for e in &mut entries {
        if let Some(path) = name_to_path.get(&e.process_name.to_lowercase()) {
            icons::request_icon_for_path(path.clone());
            e.icon_b64 = icons::get_cached_for_path(path);
        }
    }
    entries
}

#[derive(Serialize)]
pub struct DayNetworkDto {
    pub ssid: String,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub first_ts: i64,
    pub last_ts: i64,
}

/// Networks the PC was connected to on one day of the calendar.
#[tauri::command]
pub fn get_history_day_ssids(date: String) -> Vec<DayNetworkDto> {
    let Ok(conn) = Connection::open("traffic.db") else {
        return vec![];
    };
    let _ = conn.busy_timeout(Duration::from_secs(3));
    storage::query_ssids_for_day(&conn, &date)
        .map(|rows| {
            rows.into_iter()
                .map(|(ssid, bytes_in, bytes_out, first_ts, last_ts)| DayNetworkDto {
                    ssid,
                    bytes_in,
                    bytes_out,
                    first_ts,
                    last_ts,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Per-app usage on one network during one day of the calendar.
#[tauri::command]
pub fn get_history_day_processes(
    shared: State<'_, SharedState>,
    blocked: State<'_, SharedBlocked>,
    procpaths: State<'_, SharedProcPaths>,
    ssid: String,
    date: String,
) -> Vec<HistoryEntry> {
    let Ok(conn) = Connection::open("traffic.db") else {
        return vec![];
    };
    let _ = conn.busy_timeout(Duration::from_secs(3));
    let name_to_path = build_name_to_path(&shared, &blocked, &procpaths);
    let Ok(rows) = storage::query_ssid_processes_for_day(&conn, &ssid, &date) else {
        return vec![];
    };
    let mut entries: Vec<HistoryEntry> = rows
        .into_iter()
        .map(|(process_name, bytes_in, bytes_out)| HistoryEntry {
            period: String::new(),
            process_name,
            bytes_in,
            bytes_out,
            icon_b64: None,
        })
        .collect();
    for e in &mut entries {
        if let Some(path) = name_to_path.get(&e.process_name.to_lowercase()) {
            icons::request_icon_for_path(path.clone());
            e.icon_b64 = icons::get_cached_for_path(path);
        }
    }
    entries
}

#[tauri::command]
pub fn get_days_with_data(year_month: String) -> Vec<String> {
    let Ok(conn) = Connection::open("traffic.db") else {
        return vec![];
    };
    let _ = conn.busy_timeout(Duration::from_secs(3));
    let sql = "SELECT DISTINCT strftime('%Y-%m-%d', timestamp, 'unixepoch', 'localtime')
         FROM traffic
         WHERE timestamp >= CAST(strftime('%s', ?1 || '-01 00:00:00', 'utc') AS INTEGER)
           AND timestamp <  CAST(strftime('%s', date(?1 || '-01', '+1 month') || ' 00:00:00', 'utc') AS INTEGER)";
    let Ok(mut stmt) = conn.prepare(sql) else {
        return vec![];
    };
    let rows = stmt.query_map([year_month], |row| row.get::<_, String>(0));
    rows.map(|r| r.filter_map(|x| x.ok()).collect())
        .unwrap_or_default()
}

#[tauri::command]
pub fn get_icons_for_names(
    shared: State<'_, SharedState>,
    blocked: State<'_, SharedBlocked>,
    procpaths: State<'_, SharedProcPaths>,
    names: Vec<String>,
) -> HashMap<String, Option<String>> {
    let name_to_path = build_name_to_path(&shared, &blocked, &procpaths);

    let mut result = HashMap::new();
    for name in names {
        if let Some(path) = name_to_path.get(&name.to_lowercase()) {
            icons::request_icon_for_path(path.clone());
            result.insert(name, icons::get_cached_for_path(path));
        } else {
            result.insert(name, None);
        }
    }
    result
}

#[tauri::command]
pub fn list_quick_blocks(blocked: State<'_, SharedBlocked>) -> Vec<QuickBlockDto> {
    let b = blocked.lock().unwrap_or_else(|e| e.into_inner());
    b.data
        .paths
        .values()
        .map(|e| {
            icons::request_icon_for_path(e.path.clone());
            QuickBlockDto {
                path: e.path.clone(),
                filename: std::path::Path::new(&e.path)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&e.path)
                    .to_string(),
                inbound: e.inbound.clone(),
                outbound: e.outbound.clone(),
                icon_b64: icons::get_cached_for_path(&e.path),
            }
        })
        .collect()
}

#[tauri::command]
pub fn list_all_processes(shared: State<'_, SharedState>) -> Vec<ProcessPickerEntry> {
    let active_paths: HashSet<String> = {
        let st = shared.lock().unwrap_or_else(|e| e.into_inner());
        st.processes
            .values()
            .filter_map(|p| p.path.clone())
            .map(|p| p.to_lowercase())
            .collect()
    };

    let mut sys = System::new();
    sys.refresh_processes();
    let mut entries: Vec<ProcessPickerEntry> = sys
        .processes()
        .iter()
        .map(|(pid, p)| {
            let pid_u32 = pid.as_u32();
            let path = p.exe().map(|e| e.to_string_lossy().into_owned());
            let icon_b64 = if let Some(pa) = &path {
                icons::request_icon_for_path(pa.clone());
                icons::get_cached_for_path(pa)
            } else {
                None
            };
            let has_network_activity = path
                .as_ref()
                .map(|p| active_paths.contains(&p.to_lowercase()))
                .unwrap_or(false);
            ProcessPickerEntry {
                pid: pid_u32,
                name: p.name().to_string(),
                path,
                icon_b64,
                has_network_activity,
            }
        })
        .collect();
    entries.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    entries
}

#[tauri::command]
pub fn list_protect_apps(
    shared: State<'_, SharedState>,
    blocked: State<'_, SharedBlocked>,
    rules: State<'_, RulesState>,
) -> ProtectAppsResponse {
    let processes_snapshot: Vec<(u32, String, Option<String>, u64, u64)> = {
        let state = shared.lock().unwrap_or_else(|e| e.into_inner());
        state
            .processes
            .values()
            .map(|p| {
                (
                    p.pid,
                    p.name.clone(),
                    p.path.clone(),
                    p.total_bytes_in,
                    p.total_bytes_out,
                )
            })
            .collect()
    };

    let blocked_snapshot: HashMap<String, crate::blocked::BlockedEntry> = {
        let b = blocked.lock().unwrap_or_else(|e| e.into_inner());
        b.data
            .paths
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    };

    let active_profile = {
        let r = rules.lock().unwrap_or_else(|e| e.into_inner());
        r.data.active_profile.clone()
    };

    let block_all = firewall::get_block_all_status();

    let pids: Vec<u32> = processes_snapshot
        .iter()
        .map(|(pid, _, _, _, _)| *pid)
        .collect();
    let services_map = procinfo::get_all_services(&pids);
    let ports_map = procinfo::get_ports_for_pids(&pids);

    let mut apps: Vec<ProtectApp> =
        Vec::with_capacity(processes_snapshot.len() + blocked_snapshot.len());
    let mut handled_paths = HashSet::new();

    for (pid, name, path_opt, tin, tout) in processes_snapshot {
        let path_str = path_opt.as_deref().unwrap_or("");
        let entry = if !path_str.is_empty() {
            blocked_snapshot.get(&path_str.to_lowercase()).cloned()
        } else {
            None
        };
        if !path_str.is_empty() {
            handled_paths.insert(path_str.to_lowercase());
        }

        if !path_str.is_empty() {
            procinfo::request_version(path_str.to_string());
            icons::request_icon_for_path(path_str.to_string());
        }

        let services = services_map.get(&pid).cloned().unwrap_or_default();
        let ports = ports_map.get(&pid).cloned().unwrap_or_default();
        let version = if !path_str.is_empty() {
            procinfo::get_version(path_str)
        } else {
            None
        };
        let warning = if !path_str.is_empty() {
            procinfo::protected_reason(path_str, &name).map(|s| s.to_string())
        } else {
            None
        };

        let icon_b64 = if !path_str.is_empty() {
            icons::get_cached_for_path(path_str)
        } else {
            icons::get_cached(pid)
        };

        apps.push(ProtectApp {
            pid,
            name,
            path: path_opt,
            traffic_in: tin,
            traffic_out: tout,
            blocked_in: entry.as_ref().map(|e| e.inbound.is_some()).unwrap_or(false),
            blocked_out: entry
                .as_ref()
                .map(|e| e.outbound.is_some())
                .unwrap_or(false),
            is_active: true,
            last_seen: entry.as_ref().map(|e| e.last_seen).unwrap_or(0),
            version,
            services,
            ports,
            icon_b64,
            warning,
        });
    }

    for (key, entry) in &blocked_snapshot {
        if handled_paths.contains(key) {
            continue;
        }

        procinfo::request_version(entry.path.clone());
        icons::request_icon_for_path(entry.path.clone());

        let name = std::path::Path::new(&entry.path)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| entry.path.clone());
        let version = procinfo::get_version(&entry.path);

        apps.push(ProtectApp {
            pid: 0,
            name,
            path: Some(entry.path.clone()),
            traffic_in: 0,
            traffic_out: 0,
            blocked_in: entry.inbound.is_some(),
            blocked_out: entry.outbound.is_some(),
            is_active: false,
            last_seen: entry.last_seen,
            version,
            services: vec![],
            ports: vec![],
            icon_b64: icons::get_cached_for_path(&entry.path),
            warning: None,
        });
    }

    ProtectAppsResponse {
        apps,
        active_profile,
        block_all,
    }
}

#[tauri::command]
pub fn get_process_info(pid: u32) -> serde_json::Value {
    let services = procinfo::get_services(pid);
    let ports = procinfo::get_ports(pid);
    let connections = procinfo::get_active_connections(pid);
    serde_json::json!({ "services": services, "ports": ports, "connections": connections })
}

#[tauri::command]
pub fn open_file_location_cmd(path: String) -> Result<(), String> {
    if !std::path::Path::new(&path).exists() {
        return Err("File not found".into());
    }
    procinfo::open_file_location(&path).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub async fn block_process(
    shared: State<'_, SharedState>,
    blocked: State<'_, SharedBlocked>,
    pid: u32,
    path: String,
    direction: String,
) -> Result<(), String> {
    let fname_check = std::path::Path::new(&path)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    if procinfo::is_hard_protected(&path, &fname_check) {
        return Err("This process is protected by Windows and cannot be blocked.".to_string());
    }

    let shared_arc = shared.inner().clone();
    let blocked_arc = blocked.inner().clone();
    let dir = direction.to_lowercase();
    let dir_task = dir.clone();
    let path_task = path.clone();
    let result = tauri::async_runtime::spawn_blocking(move || match dir_task.as_str() {
        "in" => firewall::block_inbound(&path_task),
        _ => firewall::block_outbound(&path_task),
    })
    .await
    .map_err(|e| format!("{e}"))?;

    match result {
        Ok(name) => {
            let name_for_state = name.clone();
            let path_for_state = path.clone();
            let dir_for_state = dir.clone();
            {
                let mut st = shared_arc.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(p) = st.processes.get_mut(&pid) {
                    if dir_for_state == "in" {
                        p.blocked_in = true;
                        p.rule_in = Some(name_for_state.clone());
                    } else {
                        p.blocked_out = true;
                        p.rule_out = Some(name_for_state.clone());
                    }
                }
                let fname = std::path::Path::new(&path_for_state)
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default();
                st.push_event("block", &format!("{} blocked ({})", fname, dir_for_state));
            }
            {
                let mut b = blocked_arc.lock().unwrap_or_else(|e| e.into_inner());
                if dir == "in" {
                    b.set_inbound(&path, Some(name));
                } else {
                    b.set_outbound(&path, Some(name));
                }
            }
            Ok(())
        }
        Err(e) => {
            log(&format!("[Firewall] block failed: {e:#}"));
            Err(format!("{e:#}"))
        }
    }
}

#[tauri::command]
pub async fn unblock_process(
    shared: State<'_, SharedState>,
    blocked: State<'_, SharedBlocked>,
    pid: u32,
    direction: String,
    path: Option<String>,
) -> Result<(), String> {
    let shared_arc = shared.inner().clone();
    let blocked_arc = blocked.inner().clone();
    let dir = direction.to_lowercase();

    let (mut name_opt, mut path_opt) = {
        let st = shared_arc.lock().unwrap_or_else(|e| e.into_inner());
        match st.processes.get(&pid) {
            Some(p) => (
                if dir == "in" {
                    p.rule_in.clone()
                } else {
                    p.rule_out.clone()
                },
                p.path.clone(),
            ),
            None => (None, None),
        }
    };

    // Historical rows (pid 0) have no live state entry; find the rule through
    // the persisted blocked-app list by path instead.
    if name_opt.is_none() {
        if let Some(p) = path.as_ref() {
            let b = blocked_arc.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(entry) = b.lookup(p) {
                name_opt = if dir == "in" {
                    entry.inbound.clone()
                } else {
                    entry.outbound.clone()
                };
                if path_opt.is_none() {
                    path_opt = Some(entry.path.clone());
                }
            }
        }
    }

    let Some(name) = name_opt else {
        return Err("no rule".into());
    };
    let name_task = name.clone();
    let result = tauri::async_runtime::spawn_blocking(move || firewall::delete_rule(&name_task))
        .await
        .map_err(|e| format!("{e}"))?;
    result.map_err(|e| format!("{e:#}"))?;

    {
        let mut st = shared_arc.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = st.processes.get_mut(&pid) {
            if dir == "in" {
                p.blocked_in = false;
                p.rule_in = None;
            } else {
                p.blocked_out = false;
                p.rule_out = None;
            }
        }
        if let Some(pa) = &path_opt {
            let fname = std::path::Path::new(pa)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            st.push_event("unblock", &format!("{} allowed ({})", fname, dir));
        }
    }
    if let Some(path) = path_opt {
        let mut b = blocked_arc.lock().unwrap_or_else(|e| e.into_inner());
        if dir == "in" {
            b.set_inbound(&path, None);
        } else {
            b.set_outbound(&path, None);
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn unblock_path(
    shared: State<'_, SharedState>,
    blocked: State<'_, SharedBlocked>,
    path: String,
    direction: String,
) -> Result<(), String> {
    let shared_arc = shared.inner().clone();
    let blocked_arc = blocked.inner().clone();
    let dir = direction.to_lowercase();

    let name_opt = {
        let b = blocked_arc.lock().unwrap_or_else(|e| e.into_inner());
        b.lookup(&path)
            .and_then(|e| if dir == "in" { e.inbound } else { e.outbound })
    };
    let Some(name) = name_opt else {
        return Err("not blocked".into());
    };

    let name_task = name.clone();
    tauri::async_runtime::spawn_blocking(move || firewall::delete_rule(&name_task))
        .await
        .map_err(|e| format!("{e}"))?
        .map_err(|e| format!("{e:#}"))?;

    {
        let mut b = blocked_arc.lock().unwrap_or_else(|e| e.into_inner());
        if dir == "in" {
            b.set_inbound(&path, None);
        } else {
            b.set_outbound(&path, None);
        }
    }
    {
        let mut st = shared_arc.lock().unwrap_or_else(|e| e.into_inner());
        for p in st.processes.values_mut() {
            if p.path
                .as_ref()
                .map(|pp| pp.eq_ignore_ascii_case(&path))
                .unwrap_or(false)
            {
                if dir == "in" {
                    p.blocked_in = false;
                    p.rule_in = None;
                } else {
                    p.blocked_out = false;
                    p.rule_out = None;
                }
            }
        }
        let fname = std::path::Path::new(&path)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        st.push_event("unblock", &format!("{} allowed ({})", fname, dir));
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct BulkItem {
    pub pid: Option<u32>,
    pub path: String,
    pub name: String,
}

#[tauri::command]
pub async fn bulk_action(
    shared: State<'_, SharedState>,
    blocked: State<'_, SharedBlocked>,
    items: Vec<BulkItem>,
    action: String,
    direction: String,
) -> Result<u32, String> {
    let shared_arc = shared.inner().clone();
    let blocked_arc = blocked.inner().clone();
    let action = action.to_lowercase();
    let dir = direction.to_lowercase();
    let mut ok_count = 0u32;
    let mut fail_count = 0u32;

    let total = items.len();
    for item in items {
        let path = item.path.clone();
        let name = item.name.clone();
        let pid = item.pid;
        let act = action.clone();
        let dr = dir.clone();
        let blocked_clone = blocked_arc.clone();
        let shared_clone = shared_arc.clone();

        let res = tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<()> {
            match act.as_str() {
                "allow" => {
                    // Read the blocked entry, then release the lock before
                    // calling PowerShell / touching `shared`. Lock order here
                    // matches process.rs (shared -> blocked), so no deadlock.
                    let entry_opt = {
                        let b = blocked_clone.lock().unwrap_or_else(|e| e.into_inner());
                        b.lookup(&path)
                    };
                    if let Some(entry) = entry_opt {
                        let dirs = if dr == "both" {
                            vec!["in", "out"]
                        } else {
                            vec![dr.as_str()]
                        };
                        for d in &dirs {
                            if let Some(rule) = if *d == "in" {
                                entry.inbound.clone()
                            } else {
                                entry.outbound.clone()
                            } {
                                let _ = firewall::delete_rule(&rule);
                            }
                        }
                        let mut b = blocked_clone.lock().unwrap_or_else(|e| e.into_inner());
                        for d in &dirs {
                            if *d == "in" {
                                b.set_inbound(&path, None);
                            } else {
                                b.set_outbound(&path, None);
                            }
                        }
                    }
                    if let Some(pid) = pid {
                        let mut st = shared_clone.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(p) = st.processes.get_mut(&pid) {
                            if dr == "both" || dr == "in" {
                                p.blocked_in = false;
                                p.rule_in = None;
                            }
                            if dr == "both" || dr == "out" {
                                p.blocked_out = false;
                                p.rule_out = None;
                            }
                        }
                    }
                }
                "block" => {
                    if procinfo::is_hard_protected(&path, &name) {
                        anyhow::bail!("This process is protected and cannot be blocked");
                    }
                    let dirs = if dr == "both" {
                        vec!["in", "out"]
                    } else {
                        vec![dr.as_str()]
                    };
                    // Create the firewall rules first (no locks held), then
                    // persist both stores in short, non-overlapping scopes.
                    let mut created: Vec<(&str, String)> = Vec::new();
                    for d in dirs {
                        let rule_name = if d == "in" {
                            firewall::block_inbound(&path)?
                        } else {
                            firewall::block_outbound(&path)?
                        };
                        created.push((d, rule_name));
                    }
                    {
                        let mut b = blocked_clone.lock().unwrap_or_else(|e| e.into_inner());
                        for (d, rule_name) in &created {
                            if *d == "in" {
                                b.set_inbound(&path, Some(rule_name.clone()));
                            } else {
                                b.set_outbound(&path, Some(rule_name.clone()));
                            }
                        }
                    }
                    if let Some(pid) = pid {
                        let mut st = shared_clone.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(p) = st.processes.get_mut(&pid) {
                            for (d, rule_name) in created {
                                if d == "in" {
                                    p.blocked_in = true;
                                    p.rule_in = Some(rule_name);
                                } else {
                                    p.blocked_out = true;
                                    p.rule_out = Some(rule_name);
                                }
                            }
                        }
                    }
                }
                "remove" => {
                    let entry_opt = {
                        let b = blocked_clone.lock().unwrap_or_else(|e| e.into_inner());
                        b.lookup(&path)
                    };
                    if let Some(entry) = entry_opt {
                        if let Some(rule) = &entry.inbound {
                            let _ = firewall::delete_rule(rule);
                        }
                        if let Some(rule) = &entry.outbound {
                            let _ = firewall::delete_rule(rule);
                        }
                    }
                    {
                        let mut b = blocked_clone.lock().unwrap_or_else(|e| e.into_inner());
                        b.set_inbound(&path, None);
                        b.set_outbound(&path, None);
                    }
                    if let Some(pid) = pid {
                        let mut st = shared_clone.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(p) = st.processes.get_mut(&pid) {
                            p.blocked_in = false;
                            p.rule_in = None;
                            p.blocked_out = false;
                            p.rule_out = None;
                        }
                    }
                }
                _ => anyhow::bail!("unknown action"),
            }
            Ok(())
        })
        .await
        .map_err(|e| format!("{e}"))?;

        if res.is_ok() {
            ok_count += 1;
        } else {
            fail_count += 1;
        }
    }

    {
        let mut st = shared_arc.lock().unwrap_or_else(|e| e.into_inner());
        st.push_event(
            "bulk",
            &format!(
                "{}: {} ok / {} failed / {} total",
                action, ok_count, fail_count, total
            ),
        );
    }
    Ok(ok_count)
}

#[tauri::command]
pub fn get_process_detail(
    shared: State<'_, SharedState>,
    blocked: State<'_, SharedBlocked>,
    procpaths: State<'_, SharedProcPaths>,
    pid: u32,
    name: Option<String>,
) -> ProcessDetail {
    let name_to_path = build_name_to_path(&shared, &blocked, &procpaths);
    let (resolved_name, path) = {
        let st = shared.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = st.processes.get(&pid) {
            (p.name.clone(), p.path.clone())
        } else if let Some(n) = name.as_ref().filter(|n| !n.trim().is_empty()) {
            (n.clone(), name_to_path.get(&n.to_lowercase()).cloned())
        } else {
            (format!("PID:{}", pid), None)
        }
    };
    if let Some(p) = &path {
        if pid > 0 {
            icons::request_icon(pid, p.clone());
        } else {
            icons::request_icon_for_path(p.clone());
        }
    }
    let icon_b64 = if pid > 0 {
        icons::get_cached(pid)
    } else {
        path.as_ref().and_then(|p| icons::get_cached_for_path(p))
    };

    // Totals are per app name: a restart gives the app a new pid, but its
    // history (today / week / month / all-time) must stay attached to it.
    let by_name = !resolved_name.starts_with("PID:");
    let (today, week, month, all, hourly) = if let Ok(conn) = Connection::open("traffic.db") {
        let _ = conn.busy_timeout(Duration::from_millis(1000));
        if by_name {
            (
                storage::query_total_for_name(&conn, &resolved_name, Period::Today)
                    .unwrap_or((0, 0)),
                storage::query_total_for_name(&conn, &resolved_name, Period::Week)
                    .unwrap_or((0, 0)),
                storage::query_total_for_name(&conn, &resolved_name, Period::Month)
                    .unwrap_or((0, 0)),
                storage::query_total_for_name(&conn, &resolved_name, Period::All)
                    .unwrap_or((0, 0)),
                storage::query_hourly_today_by_name(&conn, &resolved_name).unwrap_or_default(),
            )
        } else {
            (
                storage::query_total_for_pid(&conn, pid, Period::Today).unwrap_or((0, 0)),
                storage::query_total_for_pid(&conn, pid, Period::Week).unwrap_or((0, 0)),
                storage::query_total_for_pid(&conn, pid, Period::Month).unwrap_or((0, 0)),
                storage::query_total_for_pid(&conn, pid, Period::All).unwrap_or((0, 0)),
                storage::query_hourly_today(&conn, pid).unwrap_or_default(),
            )
        }
    } else {
        ((0, 0), (0, 0), (0, 0), (0, 0), vec![])
    };
    ProcessDetail {
        pid,
        name: resolved_name,
        icon_b64,
        path,
        today_in: today.0,
        today_out: today.1,
        week_in: week.0,
        week_out: week.1,
        month_in: month.0,
        month_out: month.1,
        all_in: all.0,
        all_out: all.1,
        hourly: hourly
            .into_iter()
            .map(|(h, dl, ul)| [h as f64, dl as f64, ul as f64])
            .collect(),
    }
}

#[tauri::command]
pub fn list_rules(rules: State<'_, RulesState>) -> Vec<RuleDto> {
    rules
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .data
        .rules
        .iter()
        .map(rule_to_dto)
        .collect()
}

#[tauri::command]
pub async fn add_rule(rules: State<'_, RulesState>, rule: RuleDto) -> Result<u64, String> {
    let r = Rule {
        id: 0,
        name: rule.name,
        enabled: rule.enabled,
        program: rule.program.filter(|s| !s.is_empty()),
        service_name: rule.service_name.filter(|s| !s.is_empty()),
        direction: match rule.direction.as_str() {
            "in" => Direction::In,
            "out" => Direction::Out,
            _ => Direction::Both,
        },
        protocol: match rule.protocol.as_str() {
            "tcp" => Protocol::Tcp,
            "udp" => Protocol::Udp,
            _ => Protocol::Any,
        },
        local_port_start: rule.local_port_start,
        local_port_end: rule.local_port_end,
        remote_port_start: rule.remote_port_start,
        remote_port_end: rule.remote_port_end,
        remote_ip: rule.remote_ip.filter(|s| !s.is_empty()),
        local_ip: rule.local_ip.filter(|s| !s.is_empty()),
        interface_alias: rule.interface_alias.filter(|s| !s.is_empty()),
        action: if rule.action.as_str() == "allow" {
            Action::Allow
        } else {
            Action::Block
        },
        logic: if rule.logic.as_str() == "or" {
            Logic::Or
        } else {
            Logic::And
        },
        group: rule.group.filter(|s| !s.is_empty()),
        inherit: rule.inherit,
        priority: rule.priority,
    };
    let rules_arc = rules.inner().clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<u64, String> {
        let mut store = rules_arc.lock().unwrap_or_else(|e| e.into_inner());
        let id = store
            .add(r)
            .map_err(|e| format!("failed to save rule: {e}"))?;
        firewall::apply_all(&store);
        Ok(id)
    })
    .await
    .map_err(|e| format!("{e}"))?
}

#[tauri::command]
pub async fn delete_rule(rules: State<'_, RulesState>, id: u64) -> Result<bool, String> {
    let rules_arc = rules.inner().clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<bool, String> {
        let mut s = rules_arc.lock().unwrap_or_else(|e| e.into_inner());
        let ok = s
            .delete(id)
            .map_err(|e| format!("failed to save rule deletion: {e}"))?;
        if ok {
            firewall::apply_all(&s);
        }
        Ok(ok)
    })
    .await
    .map_err(|e| format!("{e}"))?
}

#[tauri::command]
pub async fn toggle_rule(
    rules: State<'_, RulesState>,
    id: u64,
    enabled: bool,
) -> Result<bool, String> {
    let rules_arc = rules.inner().clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<bool, String> {
        let mut s = rules_arc.lock().unwrap_or_else(|e| e.into_inner());
        let ok = s
            .toggle(id, enabled)
            .map_err(|e| format!("failed to save rule: {e}"))?;
        if ok {
            firewall::apply_all(&s);
        }
        Ok(ok)
    })
    .await
    .map_err(|e| format!("{e}"))?
}

#[tauri::command]
pub async fn reapply_rules(rules: State<'_, RulesState>) -> Result<(), String> {
    let rules_arc = rules.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let s = rules_arc.lock().unwrap_or_else(|e| e.into_inner());
        firewall::apply_all(&s);
    })
    .await
    .map_err(|e| format!("{e}"))
}

#[tauri::command]
pub fn list_groups(rules: State<'_, RulesState>) -> Vec<GroupDto> {
    rules
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .data
        .groups
        .iter()
        .map(|g| GroupDto {
            name: g.name.clone(),
            upload_kbps: g.upload_kbps,
            download_kbps: g.download_kbps,
        })
        .collect()
}

#[tauri::command]
pub async fn add_group(
    rules: State<'_, RulesState>,
    name: String,
    upload_kbps: Option<u32>,
    download_kbps: Option<u32>,
) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("required".into());
    }
    let rules_arc = rules.inner().clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let mut s = rules_arc.lock().unwrap_or_else(|e| e.into_inner());
        s.add_group(Group {
            name: name.trim().to_string(),
            upload_kbps,
            download_kbps,
        })
        .map_err(|e| format!("failed to save group: {e}"))?;
        firewall::apply_all(&s);
        Ok(())
    })
    .await
    .map_err(|e| format!("{e}"))?
}

#[tauri::command]
pub async fn delete_group(rules: State<'_, RulesState>, name: String) -> Result<(), String> {
    let rules_arc = rules.inner().clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let mut s = rules_arc.lock().unwrap_or_else(|e| e.into_inner());
        let deleted = s
            .delete_group(&name)
            .map_err(|e| format!("failed to save group deletion: {e}"))?;
        if deleted {
            firewall::apply_all(&s);
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("{e}"))?
}

#[tauri::command]
pub fn get_blocklist(rules: State<'_, RulesState>) -> Vec<String> {
    rules
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .data
        .blocklist_ips
        .clone()
}

#[tauri::command]
pub async fn set_blocklist(rules: State<'_, RulesState>, ips: Vec<String>) -> Result<(), String> {
    let clean: Vec<String> = ips
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let rules_arc = rules.inner().clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let mut s = rules_arc.lock().unwrap_or_else(|e| e.into_inner());
        s.set_blocklist(clean)
            .map_err(|e| format!("failed to save IP blocklist: {e}"))?;
        firewall::apply_all(&s);
        Ok(())
    })
    .await
    .map_err(|e| format!("{e}"))?
}

#[tauri::command]
pub fn kill_process_cmd(pid: u32) -> Result<(), String> {
    if pid == 0 || pid == std::process::id() {
        return Err("invalid or protected process ID".into());
    }
    // Refuse to end Windows-critical processes from the UI (lsass, services,
    // Defender, …) — terminating them can crash or destabilise the system.
    let mut sys = System::new();
    sys.refresh_processes();
    if let Some(p) = sys.process(sysinfo::Pid::from_u32(pid)) {
        let name = p.name().to_string();
        let path = p.exe().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
        if procinfo::is_hard_protected(&path, &name) {
            return Err(format!("{name} is a protected Windows process and cannot be ended."));
        }
    }
    firewall::kill_process(pid).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub async fn set_block_all(shared: State<'_, SharedState>, enable: bool) -> Result<(), String> {
    let shared_arc = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        firewall::set_block_all(enable).map_err(|e| format!("{e:#}"))?;
        let mut st = shared_arc.lock().unwrap_or_else(|e| e.into_inner());
        st.push_event(
            "block_all",
            if enable {
                "Block All enabled"
            } else {
                "Block All disabled"
            },
        );
        Ok(())
    })
    .await
    .map_err(|e| format!("{e}"))?
}

#[tauri::command]
pub fn get_block_all_status() -> bool {
    firewall::get_block_all_status()
}

#[tauri::command]
pub fn get_scanned_devices() -> Vec<DeviceInfo> {
    crate::network::scan_network()
}

#[derive(Serialize)]
pub struct GraphHistoryDto {
    pub granularity: String,
    pub points: Vec<[f64; 3]>,
}

#[tauri::command]
pub fn get_history_graph(hours: f64) -> GraphHistoryDto {
    if let Ok(conn) = Connection::open("traffic.db") {
        let _ = conn.busy_timeout(Duration::from_secs(3));
        if let Ok(series) = storage::query_graph_history(&conn, hours) {
            return GraphHistoryDto {
                granularity: series.granularity.to_string(),
                points: series.points,
            };
        }
    }
    GraphHistoryDto {
        granularity: "day".to_string(),
        points: vec![],
    }
}

#[tauri::command]
pub fn get_mini_data(
    shared: State<'_, SharedState>,
    settings: State<'_, SharedSettings>,
) -> MiniData {
    let st = shared.lock().unwrap_or_else(|e| e.into_inner());
    let s = settings.lock().unwrap_or_else(|e| e.into_inner());
    MiniData {
        mode: s.data.mini_mode.clone(),
        down_rate: st.current_down_rate,
        up_rate: st.current_up_rate,
        today_in: st.sys_totals.today_in,
        today_out: st.sys_totals.today_out,
        history: st
            .bandwidth_history
            .iter()
            .map(|x| [x.time, x.down])
            .collect(),
        history_up: st
            .bandwidth_history
            .iter()
            .map(|x| [x.time, x.up])
            .collect(),
        theme: s.data.theme.clone(),
    }
}

#[tauri::command]
pub fn get_mini_mode(settings: State<'_, SharedSettings>) -> String {
    settings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .data
        .mini_mode
        .clone()
}

#[tauri::command]
pub fn set_mini_mode(settings: State<'_, SharedSettings>, mode: String) -> Result<(), String> {
    settings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .set_mini_mode(mode)
        .map_err(|e| format!("failed to save mini mode: {e}"))
}

#[tauri::command]
pub fn get_history_daily_graph(
    process_name: String,
    date: String,
    ssid: Option<String>,
) -> Vec<[f64; 3]> {
    if let Ok(conn) = Connection::open("traffic.db") {
        let _ = conn.busy_timeout(Duration::from_secs(3));
        storage::query_process_daily_graph(&conn, &process_name, &date, ssid.as_deref())
            .unwrap_or_default()
    } else {
        vec![]
    }
}

#[tauri::command]
pub fn get_settings(settings: State<'_, SharedSettings>) -> Settings {
    settings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .data
        .clone()
}

#[tauri::command]
pub fn set_setting(
    settings: State<'_, SharedSettings>,
    key: String,
    value: serde_json::Value,
) -> Result<(), String> {
    let mut s = settings.lock().unwrap_or_else(|e| e.into_inner());
    match key.as_str() {
        "speed_units" => {
            s.data.speed_units = value.as_str().unwrap_or("auto").to_string();
        }
        "time_format" => {
            s.data.time_format = value.as_str().unwrap_or("24h").to_string();
        }
        "cleanup_uninstalled" => {
            s.data.cleanup_uninstalled = value.as_bool().unwrap_or(true);
        }
        "cleanup_inactive" => {
            s.data.cleanup_inactive = value.as_bool().unwrap_or(false);
        }
        "cleanup_threshold_days" => {
            s.data.cleanup_threshold_days = value.as_u64().unwrap_or(30) as u32;
        }
        "sort_key" => {
            s.data.sort_key = value.as_str().unwrap_or("name").to_string();
        }
        "sort_asc" => {
            s.data.sort_asc = value.as_bool().unwrap_or(true);
        }
        "graph_scale" => {
            s.data.graph_scale = value.as_str().unwrap_or("auto").to_string();
        }
        "theme" => {
            s.data.theme = value.as_str().unwrap_or("light").to_string();
        }
        "quota_daily_gb" => {
            let v = value.as_f64().unwrap_or(0.0);
            s.data.quota_daily_gb = if v.is_finite() && v > 0.0 { v } else { 0.0 };
        }
        "quota_monthly_gb" => {
            let v = value.as_f64().unwrap_or(0.0);
            s.data.quota_monthly_gb = if v.is_finite() && v > 0.0 { v } else { 0.0 };
        }
        "quota_alert_pct" => {
            s.data.quota_alert_pct = value.as_u64().unwrap_or(80).clamp(1, 99) as u32;
        }
        "quota_email_enabled" => {
            s.data.quota_email_enabled = value.as_bool().unwrap_or(false);
        }
        "smtp_host" => {
            s.data.smtp_host = value.as_str().unwrap_or("").trim().to_string();
        }
        "smtp_port" => {
            s.data.smtp_port = value.as_u64().unwrap_or(587).clamp(1, 65535) as u16;
        }
        "smtp_user" => {
            s.data.smtp_user = value.as_str().unwrap_or("").trim().to_string();
        }
        "smtp_pass" => {
            s.data.smtp_pass = value.as_str().unwrap_or("").to_string();
        }
        "smtp_from" => {
            s.data.smtp_from = value.as_str().unwrap_or("").trim().to_string();
        }
        "quota_email_to" => {
            s.data.quota_email_to = value.as_str().unwrap_or("").trim().to_string();
        }
        _ => return Err(format!("unknown setting: {}", key)),
    }
    s.save()
        .map_err(|e| format!("failed to save settings: {e}"))?;
    Ok(())
}

#[tauri::command]
pub fn get_app_qos(qos: State<'_, SharedQos>, path: String) -> QosEntry {
    let q = qos.lock().unwrap_or_else(|e| e.into_inner());
    q.get(&path).unwrap_or_else(|| QosEntry {
        path: path.clone(),
        name: std::path::Path::new(&path)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default(),
        upload_limit_kbps: 0,
        priority: "normal".to_string(),
    })
}

#[tauri::command]
pub async fn set_app_qos(
    shared: State<'_, SharedState>,
    qos: State<'_, SharedQos>,
    path: String,
    name: String,
    upload_limit_kbps: u64,
    priority: String,
) -> Result<QosEntry, String> {
    let path = path.trim().to_string();
    if path.is_empty() {
        return Err("This app has no executable path, so a limit cannot be applied.".to_string());
    }
    let fname = std::path::Path::new(&path)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| name.clone());
    if procinfo::is_hard_protected(&path, &fname) {
        return Err("This is a protected Windows process and cannot be limited.".to_string());
    }
    let priority = match priority.as_str() {
        "high" => "high",
        "low" => "low",
        _ => "normal",
    }
    .to_string();
    let entry = QosEntry {
        path: path.clone(),
        name: name.clone(),
        upload_limit_kbps: qos::clamp_limit(upload_limit_kbps),
        priority,
    };
    let qos_arc = qos.inner().clone();
    let entry_task = entry.clone();
    let path_key = path.to_lowercase();
    let path_key_task = path_key.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        // Only persist after Windows accepted the policy, so qos.json always
        // mirrors what is actually enforced.
        let script = qos::apply_script(&entry_task);
        qos::run_ps(&script)?;
        let mut q = qos_arc.lock().unwrap_or_else(|e| e.into_inner());
        if entry_task.is_active() {
            q.data.apps.insert(path_key_task, entry_task.clone());
        } else {
            q.data.apps.remove(&path_key_task);
        }
        q.save().map_err(|e| format!("failed to save qos.json: {e}"))?;
        Ok(())
    })
    .await
    .map_err(|e| format!("{e}"))??;

    // Apply the CPU priority class to instances that are already running.
    let pids: Vec<u32> = {
        let st = shared.lock().unwrap_or_else(|e| e.into_inner());
        st.processes
            .values()
            .filter(|p| {
                p.path
                    .as_ref()
                    .map(|pa| pa.to_lowercase() == path_key)
                    .unwrap_or(false)
            })
            .map(|p| p.pid)
            .collect()
    };
    for pid in pids {
        if pid > 0 {
            qos::set_process_priority(pid, &entry.priority);
        }
    }
    log(&format!(
        "[QoS] {}: upload limit {} KB/s, priority {}",
        entry.name, entry.upload_limit_kbps, entry.priority
    ));
    Ok(entry)
}

#[tauri::command]
pub fn get_live_connections(shared: State<'_, SharedState>) -> Vec<procinfo::LiveSocket> {
    let mut names = procinfo::cached_process_names();
    {
        let st = shared.lock().unwrap_or_else(|e| e.into_inner());
        for p in st.processes.values() {
            if p.pid > 0 && !p.name.is_empty() {
                names.insert(p.pid, p.name.clone());
            }
        }
    }
    procinfo::get_all_sockets(&names)
}

#[derive(Serialize)]
pub struct QuotaStatusDto {
    pub today_used: u64,
    pub month_used: u64,
    pub daily_quota_bytes: u64,
    pub monthly_quota_bytes: u64,
    pub alert_pct: u32,
    pub email_enabled: bool,
    pub email_to: String,
}

#[tauri::command]
pub fn get_quota_status(
    shared: State<'_, SharedState>,
    settings: State<'_, SharedSettings>,
) -> QuotaStatusDto {
    let s = settings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .data
        .clone();
    let st = shared.lock().unwrap_or_else(|e| e.into_inner());
    QuotaStatusDto {
        today_used: st.sys_totals.today_in.saturating_add(st.sys_totals.today_out),
        month_used: st.sys_totals.month_in.saturating_add(st.sys_totals.month_out),
        daily_quota_bytes: quota::quota_bytes(s.quota_daily_gb),
        monthly_quota_bytes: quota::quota_bytes(s.quota_monthly_gb),
        alert_pct: s.quota_alert_pct,
        email_enabled: s.quota_email_enabled,
        email_to: s.quota_email_to,
    }
}

#[tauri::command]
pub async fn send_test_email(settings: State<'_, SharedSettings>) -> Result<(), String> {
    let s = settings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .data
        .clone();
    let body = "This is a test email from Data Tracker.\n\nIf you received it, quota alert emails are configured correctly.\n";
    tauri::async_runtime::spawn_blocking(move || quota::send_email(&s, "Data Tracker test email", body))
        .await
        .map_err(|e| format!("{e}"))?
}

#[tauri::command]
pub fn list_profiles(rules: State<'_, RulesState>) -> (Vec<String>, String) {
    let r = rules.lock().unwrap_or_else(|e| e.into_inner());
    (r.list_profiles(), r.data.active_profile.clone())
}

#[tauri::command]
pub fn save_profile(rules: State<'_, RulesState>, name: String) -> Result<(), String> {
    rules
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .save_as_profile(&name)
}

#[tauri::command]
pub async fn switch_profile(rules: State<'_, RulesState>, name: String) -> Result<(), String> {
    let rules_arc = rules.inner().clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let mut r = rules_arc.lock().unwrap_or_else(|e| e.into_inner());
        r.switch_profile(&name)?;
        firewall::apply_all(&r);
        Ok(())
    })
    .await
    .map_err(|e| format!("{e}"))?
}

#[tauri::command]
pub async fn delete_profile(rules: State<'_, RulesState>, name: String) -> Result<bool, String> {
    let rules_arc = rules.inner().clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<bool, String> {
        let mut r = rules_arc.lock().unwrap_or_else(|e| e.into_inner());
        let deleted = r
            .delete_profile(&name)
            .map_err(|e| format!("failed to delete profile: {e}"))?;
        if deleted && !name.eq_ignore_ascii_case(&r.data.active_profile) {
            firewall::apply_all(&r);
        }
        Ok(deleted)
    })
    .await
    .map_err(|e| format!("{e}"))?
}

#[tauri::command]
pub fn get_cleanup_log(rules: State<'_, RulesState>) -> Vec<CleanupLogEntry> {
    rules
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .data
        .cleanup_log
        .iter()
        .map(|e| CleanupLogEntry {
            timestamp: e.timestamp,
            kind: e.kind.clone(),
            app_name: e.app_name.clone(),
            app_path: e.app_path.clone(),
            reason: e.reason.clone(),
        })
        .collect()
}

#[tauri::command]
pub fn run_cleanup_now(
    shared: State<'_, SharedState>,
    blocked: State<'_, SharedBlocked>,
    rules: State<'_, RulesState>,
    settings: State<'_, SharedSettings>,
) -> u32 {
    let s = settings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .data
        .clone();
    let events = run_cleanup_impl(&shared, &blocked, &s);
    let n = events.len() as u32;
    if n > 0 {
        let mut r = rules.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(error) = r.log_cleanup(events.clone()) {
            log(&format!("[Cleanup] failed to persist cleanup log: {error}"));
        }
    }
    {
        let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
        st.push_event("cleanup", &format!("cleanup: {} apps removed", n));
    }
    n
}

pub fn run_cleanup_impl(
    shared: &SharedState,
    blocked: &SharedBlocked,
    settings: &Settings,
) -> Vec<CleanupEvent> {
    let now = now_unix();
    let threshold_secs = (settings.cleanup_threshold_days as i64) * 86400;
    let mut to_remove: Vec<(String, String, String, String)> = Vec::new();

    {
        let state = shared.lock().unwrap_or_else(|e| e.into_inner());
        let b = blocked.lock().unwrap_or_else(|e| e.into_inner());
        for entry in b.data.paths.values() {
            let name = std::path::Path::new(&entry.path)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| entry.path.clone());

            if settings.cleanup_uninstalled && !std::path::Path::new(&entry.path).exists() {
                to_remove.push((
                    entry.path.clone(),
                    name,
                    "uninstalled".to_string(),
                    "File no longer exists on disk".into(),
                ));
                continue;
            }
            if settings.cleanup_inactive {
                let in_state = state.processes.values().any(|p| {
                    p.path
                        .as_deref()
                        .map(|pp| pp.eq_ignore_ascii_case(&entry.path))
                        .unwrap_or(false)
                });
                if !in_state && entry.last_seen > 0 && (now - entry.last_seen) > threshold_secs {
                    to_remove.push((
                        entry.path.clone(),
                        name,
                        "inactive".to_string(),
                        format!("Inactive for {} days", settings.cleanup_threshold_days),
                    ));
                }
            }
        }
    }

    if to_remove.is_empty() {
        return vec![];
    }

    let mut events = Vec::new();
    {
        let mut b = blocked.lock().unwrap_or_else(|e| e.into_inner());
        for (path, name, kind, reason) in &to_remove {
            if let Some(entry) = b.lookup(path) {
                if let Some(rule) = &entry.inbound {
                    let _ = firewall::delete_rule(rule);
                }
                if let Some(rule) = &entry.outbound {
                    let _ = firewall::delete_rule(rule);
                }
            }
            b.data.paths.remove(&path.to_lowercase());
            events.push(CleanupEvent {
                timestamp: now,
                kind: kind.clone(),
                app_name: name.clone(),
                app_path: path.clone(),
                reason: reason.clone(),
            });
        }
        b.save();
    }
    events
}

pub fn purge_protected_blocks(blocked: &SharedBlocked) -> usize {
    let mut b = blocked.lock().unwrap_or_else(|e| e.into_inner());
    let mut to_remove: Vec<String> = Vec::new();
    let mut count = 0;
    for (key, entry) in &b.data.paths {
        let name = std::path::Path::new(&entry.path)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        if procinfo::is_hard_protected(&entry.path, &name) {
            if let Some(rule) = &entry.inbound {
                let _ = firewall::delete_rule(rule);
            }
            if let Some(rule) = &entry.outbound {
                let _ = firewall::delete_rule(rule);
            }
            to_remove.push(key.clone());
        }
    }
    for k in &to_remove {
        b.data.paths.remove(k);
        count += 1;
    }
    if count > 0 {
        b.save();
    }
    count
}

#[tauri::command]
pub async fn list_firewall_rules() -> Vec<FirewallRuleDto> {
    tauri::async_runtime::spawn_blocking(list_firewall_rules_impl)
        .await
        .unwrap_or_default()
}

fn list_firewall_rules_impl() -> Vec<FirewallRuleDto> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
$rules = Get-NetFirewallRule -DisplayName 'GWRS-*'
if (-not $rules) { Write-Output '[]'; exit }
$out = @()
foreach ($r in $rules) {
    $prog = $null
    try {
        $af = $r | Get-NetFirewallApplicationFilter
        if ($af) { $prog = $af.Program }
    } catch {}
    $out += [PSCustomObject]@{
        DisplayName = $r.DisplayName
        Direction   = [string]$r.Direction
        Action      = [string]$r.Action
        Enabled     = [string]$r.Enabled
        Program     = $prog
    }
}
if ($out.Count -eq 0) { Write-Output '[]' }
else { $out | ConvertTo-Json -Compress -Depth 3 }
"#;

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
        .output();

    let Ok(out) = out else {
        return vec![];
    };
    let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if raw.is_empty() {
        return vec![];
    }

    #[derive(Deserialize)]
    struct PsRule {
        #[serde(rename = "DisplayName", default)]
        display_name: String,
        #[serde(rename = "Direction", default)]
        direction: String,
        #[serde(rename = "Action", default)]
        action: String,
        #[serde(rename = "Enabled", default)]
        enabled: String,
        #[serde(rename = "Program", default)]
        program: Option<String>,
    }

    let parsed: serde_json::Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(_) => return vec![],
    };

    let ps_rules: Vec<PsRule> = match parsed {
        serde_json::Value::Array(arr) => arr
            .into_iter()
            .filter_map(|v| serde_json::from_value(v).ok())
            .collect(),
        serde_json::Value::Object(_) => serde_json::from_value(parsed)
            .ok()
            .map(|r| vec![r])
            .unwrap_or_default(),
        _ => vec![],
    };

    let mut result: Vec<FirewallRuleDto> = ps_rules
        .into_iter()
        .map(|r| {
            let category = categorize_fw(&r.display_name);
            let app_name = r.program.as_ref().and_then(|p| {
                if p.is_empty() || p.eq_ignore_ascii_case("Any") {
                    None
                } else {
                    std::path::Path::new(p)
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                }
            });
            let icon_b64 = r.program.as_ref().and_then(|p| {
                if p.is_empty() || p.eq_ignore_ascii_case("Any") {
                    return None;
                }
                crate::icons::request_icon_for_path(p.clone());
                crate::icons::get_cached_for_path(p)
            });
            FirewallRuleDto {
                display_name: r.display_name,
                program: r.program,
                direction: r.direction,
                action: r.action,
                enabled: r.enabled.eq_ignore_ascii_case("True"),
                category: category.to_string(),
                app_name,
                icon_b64,
            }
        })
        .collect();

    result.sort_by(|a, b| {
        a.category.cmp(&b.category).then(
            a.app_name
                .as_deref()
                .unwrap_or("")
                .cmp(b.app_name.as_deref().unwrap_or("")),
        )
    });
    result
}

fn categorize_fw(display_name: &str) -> &'static str {
    if display_name.starts_with("GWRS-APP-") {
        return "quick-block";
    }
    if display_name.starts_with("GWRS-BLOCK-ALL-ALLOW") {
        return "block-all-exempt";
    }
    if display_name.starts_with("GWRS-BLOCK-ALL-") {
        return "block-all";
    }
    if display_name.starts_with("GWRS-blocklist-") {
        return "blocklist";
    }
    if display_name.starts_with("GWRS-") {
        return "manual-rule";
    }
    "other"
}

#[tauri::command]
pub async fn remove_firewall_rule(
    shared: State<'_, SharedState>,
    blocked: State<'_, SharedBlocked>,
    rules: State<'_, RulesState>,
    name: String,
) -> Result<(), String> {
    let shared_arc = shared.inner().clone();
    let blocked_arc = blocked.inner().clone();
    let rules_arc = rules.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        remove_firewall_rule_impl(&shared_arc, &blocked_arc, &rules_arc, name)
    })
    .await
    .map_err(|e| format!("{e}"))?
}

fn remove_firewall_rule_impl(
    shared: &SharedState,
    blocked: &SharedBlocked,
    rules: &RulesState,
    name: String,
) -> Result<(), String> {
    // Special-case Block All rules: turn off Block All entirely.
    // The "ALLOW-DEFENDER-*" exempt rules are also prefixed with
    // GWRS-BLOCK-ALL-, so exclude them.
    if name.starts_with("GWRS-BLOCK-ALL-") && !name.starts_with("GWRS-BLOCK-ALL-ALLOW") {
        crate::firewall::set_block_all(false).map_err(|e| format!("{e:#}"))?;
        let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
        st.push_event("block_all", "Block All disabled (rule deleted)");
        crate::log(&format!(
            "[Firewall] removed block-all rule {:?} → Block All disabled",
            name
        ));
        return Ok(());
    }

    // 1. Delete the actual Windows firewall rule.
    crate::firewall::delete_rule(&name).map_err(|e| format!("{e:#}"))?;

    // Manual rules are named "GWRS-{id}-..." and stored in rules.json; drop
    // the stored rule too so it does not linger in Protect -> Manual Rules.
    if let Some(rest) = name.strip_prefix("GWRS-") {
        if let Some(id) = rest.split('-').next().and_then(|s| s.parse::<u64>().ok()) {
            let mut rs = rules.lock().unwrap_or_else(|e| e.into_inner());
            if rs.data.rules.iter().any(|r| r.id == id) {
                let _ = rs.delete(id);
            }
        }
    }

    // 2. Find the corresponding app path in blocked.json and clear it.
    let mut matched_path: Option<String> = None;
    let mut cleared_in = false;
    let mut cleared_out = false;
    {
        let mut b = blocked.lock().unwrap_or_else(|e| e.into_inner());
        let mut to_remove: Vec<String> = Vec::new();
        for (key, entry) in b.data.paths.iter_mut() {
            if entry.inbound.as_deref() == Some(name.as_str()) {
                entry.inbound = None;
                cleared_in = true;
                matched_path = Some(entry.path.clone());
            }
            if entry.outbound.as_deref() == Some(name.as_str()) {
                entry.outbound = None;
                cleared_out = true;
                matched_path = Some(entry.path.clone());
            }
            if entry.inbound.is_none() && entry.outbound.is_none() {
                to_remove.push(key.clone());
            }
        }
        for k in &to_remove {
            b.data.paths.remove(k);
        }
        if !to_remove.is_empty() || cleared_in || cleared_out {
            b.save();
        }
    }

    // 3. Update the live process state so the UI reflects it immediately.
    //    `ref` keeps matched_path alive for the log line below.
    if let Some(ref path) = matched_path {
        let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
        for p in st.processes.values_mut() {
            if p.path
                .as_ref()
                .map(|pp| pp.eq_ignore_ascii_case(path.as_str()))
                .unwrap_or(false)
            {
                if cleared_in {
                    p.blocked_in = false;
                    p.rule_in = None;
                }
                if cleared_out {
                    p.blocked_out = false;
                    p.rule_out = None;
                }
            }
        }
        let fname = std::path::Path::new(path.as_str())
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let dirs: Vec<&str> = [
            if cleared_in { Some("in") } else { None },
            if cleared_out { Some("out") } else { None },
        ]
        .iter()
        .filter_map(|x| *x)
        .collect();
        if !dirs.is_empty() {
            st.push_event(
                "unblock",
                &format!("{} allowed ({})", fname, dirs.join(",")),
            );
        }
    }

    crate::log(&format!(
        "[Firewall] removed rule {:?} → path={:?} in={} out={}",
        name, matched_path, cleared_in, cleared_out
    ));

    Ok(())
}

/* ============================================================
Wi-Fi / Network Profile history
============================================================ */

#[derive(Serialize)]
pub struct SsidProfileDto {
    pub ssid: String,
    pub all_in: u64,
    pub all_out: u64,
    pub today_in: u64,
    pub today_out: u64,
    pub first_seen: i64,
    pub last_seen: i64,
    pub days_active: u32,
    pub is_current: bool,
}

#[derive(Serialize)]
pub struct SsidSummaryDto {
    pub ssid: String,
    pub today_in: u64,
    pub today_out: u64,
    pub week_in: u64,
    pub week_out: u64,
    pub month_in: u64,
    pub month_out: u64,
    pub year_in: u64,
    pub year_out: u64,
    pub all_in: u64,
    pub all_out: u64,
    pub first_seen: i64,
    pub last_seen: i64,
    pub days_active: u32,
}

#[derive(Serialize)]
pub struct SsidDayDto {
    pub date: String,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub first_ts: i64,
    pub last_ts: i64,
}

#[derive(Serialize)]
pub struct SsidProcessDto {
    pub process_name: String,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub icon_b64: Option<String>,
}

fn open_traffic_db() -> Option<Connection> {
    let conn = Connection::open("traffic.db").ok()?;
    let _ = conn.busy_timeout(Duration::from_millis(500));
    Some(conn)
}

#[tauri::command]
pub fn list_ssids() -> Vec<String> {
    let Some(conn) = open_traffic_db() else {
        return vec![];
    };
    crate::storage::query_ssid_profiles(&conn)
        .map(|rows| rows.into_iter().map(|r| r.ssid).collect())
        .unwrap_or_default()
}

#[tauri::command]
pub fn get_ssid_profiles(current: State<'_, crate::network::SharedSsid>) -> Vec<SsidProfileDto> {
    let current_ssid = current.lock().map(|s| s.clone()).unwrap_or_default();
    let Some(conn) = open_traffic_db() else {
        return vec![];
    };
    let Ok(rows) = crate::storage::query_ssid_profiles(&conn) else {
        return vec![];
    };
    rows.into_iter()
        .map(|r| SsidProfileDto {
            is_current: r.ssid == current_ssid,
            ssid: r.ssid,
            all_in: r.all_in,
            all_out: r.all_out,
            today_in: r.today_in,
            today_out: r.today_out,
            first_seen: r.first_seen,
            last_seen: r.last_seen,
            days_active: r.days_active,
        })
        .collect()
}

#[tauri::command]
pub fn get_ssid_summary(ssid: String) -> Option<SsidSummaryDto> {
    let conn = open_traffic_db()?;
    let r = crate::storage::query_ssid_summary(&conn, &ssid).ok()??;
    Some(SsidSummaryDto {
        ssid,
        today_in: r.today_in,
        today_out: r.today_out,
        week_in: r.week_in,
        week_out: r.week_out,
        month_in: r.month_in,
        month_out: r.month_out,
        year_in: r.year_in,
        year_out: r.year_out,
        all_in: r.all_in,
        all_out: r.all_out,
        first_seen: r.first_seen,
        last_seen: r.last_seen,
        days_active: r.days_active,
    })
}

#[tauri::command]
pub fn get_ssid_daily(ssid: String) -> Vec<SsidDayDto> {
    let Some(conn) = open_traffic_db() else {
        return vec![];
    };
    crate::storage::query_ssid_daily(&conn, &ssid)
        .map(|rows| {
            rows.into_iter()
                .map(|d| SsidDayDto {
                    date: d.date,
                    bytes_in: d.bytes_in,
                    bytes_out: d.bytes_out,
                    first_ts: d.first_ts,
                    last_ts: d.last_ts,
                })
                .collect()
        })
        .unwrap_or_default()
}

#[tauri::command]
pub fn get_ssid_processes_cmd(
    shared: State<'_, SharedState>,
    blocked: State<'_, SharedBlocked>,
    procpaths: State<'_, SharedProcPaths>,
    ssid: String,
    since: Option<i64>,
) -> Vec<SsidProcessDto> {
    let Some(conn) = open_traffic_db() else {
        return vec![];
    };
    let name_to_path = build_name_to_path(&shared, &blocked, &procpaths);

    let Ok(rows) = crate::storage::query_ssid_processes(&conn, &ssid, since) else {
        return vec![];
    };
    let mut out: Vec<SsidProcessDto> = rows
        .into_iter()
        .map(|(name, bi, bo)| SsidProcessDto {
            process_name: name,
            bytes_in: bi,
            bytes_out: bo,
            icon_b64: None,
        })
        .collect();

    for e in &mut out {
        if let Some(path) = name_to_path.get(&e.process_name.to_lowercase()) {
            icons::request_icon_for_path(path.clone());
            e.icon_b64 = icons::get_cached_for_path(path);
        }
    }
    out
}

/* ============================================================
Network / System commands
============================================================ */

const AUTOSTART_TASK: &str = "Data Tracker";

fn decode_maybe_utf16(bytes: &[u8]) -> String {
    let bom = bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE;
    let no_bom_utf16 =
        bytes.len() > 8 && bytes.iter().skip(1).step_by(2).take(8).all(|&b| b == 0);
    if bom || no_bom_utf16 {
        let data = if bom { &bytes[2..] } else { bytes };
        let units: Vec<u16> = data
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    String::from_utf8_lossy(bytes).to_string()
}

fn autostart_user_sid() -> String {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    if let Ok(o) = std::process::Command::new("whoami")
        .args(["/user", "/fo", "csv", "/nh"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        if o.status.success() {
            let s = String::from_utf8_lossy(&o.stdout);
            if let Some(idx) = s.rfind("\"S-1-") {
                let rest = &s[idx + 1..];
                if let Some(end) = rest.find('"') {
                    return rest[..end].to_string();
                }
            }
        }
    }
    let user = std::env::var("USERNAME").unwrap_or_default();
    match std::env::var("USERDOMAIN") {
        Ok(d) if !d.is_empty() => format!("{d}\\{user}"),
        _ => user,
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn autostart_task_xml(exe: &str) -> String {
    let sid = xml_escape(&autostart_user_sid());
    let dir = std::path::Path::new(exe)
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Author>Data Tracker</Author>
    <Description>Starts Data Tracker automatically at Windows logon so network usage is tracked from the moment the system starts.</Description>
    <URI>\{task}</URI>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <UserId>{sid}</UserId>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{sid}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>7</Priority>
    <RestartOnFailure>
      <Interval>PT1M</Interval>
      <Count>3</Count>
    </RestartOnFailure>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{exe}</Command>
      <Arguments>--autostart</Arguments>
      <WorkingDirectory>{dir}</WorkingDirectory>
    </Exec>
  </Actions>
</Task>
"#,
        task = AUTOSTART_TASK,
        sid = sid,
        exe = xml_escape(exe),
        dir = xml_escape(&dir),
    )
}

fn query_autostart_task_xml() -> Option<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let out = std::process::Command::new("schtasks")
        .args(["/Query", "/TN", AUTOSTART_TASK, "/XML"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(decode_maybe_utf16(&out.stdout))
}

fn autostart_task_matches(xml: &str, exe: &str) -> bool {
    xml.contains(&format!("<Command>{}</Command>", xml_escape(exe)))
        && xml.contains("<Arguments>--autostart</Arguments>")
        && xml.contains("<LogonType>InteractiveToken</LogonType>")
        && xml.contains("<RunLevel>HighestAvailable</RunLevel>")
        && xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>")
        && xml.contains("<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>")
        && xml.contains("<RestartOnFailure>")
}

fn register_autostart_task() -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let exe = std::env::current_exe()
        .map_err(|e| format!("{e}"))?
        .to_string_lossy()
        .to_string();
    let xml = autostart_task_xml(&exe);
    let xml_path = std::env::temp_dir().join("datatracker-autostart-task.xml");
    let mut bytes: Vec<u8> = vec![0xFF, 0xFE];
    for unit in xml.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    std::fs::write(&xml_path, bytes).map_err(|e| format!("{e}"))?;
    let out = std::process::Command::new("schtasks")
        .args([
            "/Create",
            "/F",
            "/TN",
            AUTOSTART_TASK,
            "/XML",
            &xml_path.to_string_lossy(),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("{e}"))?;
    let _ = std::fs::remove_file(&xml_path);
    if !out.status.success() {
        let msg = format!(
            "{} {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        return Err(msg.trim().to_string());
    }
    Ok(())
}

/// Keeps the logon task in sync with the current exe location: re-registers it
/// if it was removed, points elsewhere (folder moved), or uses old defaults.
pub fn ensure_autostart_task(settings: &SharedSettings) {
    let enabled = settings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .data
        .start_with_windows;
    if !enabled {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let exe = exe.to_string_lossy().to_string();
    if let Some(xml) = query_autostart_task_xml() {
        if autostart_task_matches(&xml, &exe) {
            return;
        }
    }
    match register_autostart_task() {
        Ok(()) => crate::log("[Autostart] scheduled task registered for current exe"),
        Err(e) => crate::log(&format!("[Autostart] failed to register scheduled task: {e}")),
    }
}

#[tauri::command]
pub fn diagnose_ssid(ssid: State<'_, crate::network::SharedSsid>) -> String {
    ssid.lock()
        .map(|s| s.clone())
        .unwrap_or_else(|_| "Unknown".to_string())
}

#[tauri::command]
pub fn get_autostart_status() -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    std::process::Command::new("schtasks")
        .args(["/Query", "/TN", AUTOSTART_TASK])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[tauri::command]
pub async fn set_autostart(
    settings: State<'_, SharedSettings>,
    enable: bool,
) -> Result<(), String> {
    let settings_arc = settings.inner().clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        if enable {
            register_autostart_task()?;
        } else {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            let _ = std::process::Command::new("schtasks")
                .args(["/Delete", "/F", "/TN", AUTOSTART_TASK])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
        }
        let mut s = settings_arc.lock().unwrap_or_else(|e| e.into_inner());
        let previous = s.data.start_with_windows;
        s.data.start_with_windows = enable;
        if let Err(error) = s.save() {
            s.data.start_with_windows = previous;
            return Err(format!("failed to save autostart setting: {error}"));
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("{e}"))?
}

#[tauri::command]
pub async fn clear_traffic_history(days_to_keep: u32) -> Result<u64, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<u64, String> {
        let conn = Connection::open("traffic.db").map_err(|e| format!("{e}"))?;
        let _ = conn.busy_timeout(Duration::from_millis(2000));
        storage::purge_old_history(&conn, days_to_keep).map_err(|e| format!("{e}"))
    })
    .await
    .map_err(|e| format!("{e}"))?
}
