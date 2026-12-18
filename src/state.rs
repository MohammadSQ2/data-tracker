use serde::Serialize;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub struct ProcessLiveStats {
    pub pid: u32,
    pub name: String,
    pub path: Option<String>,
    pub total_bytes_in: u64,
    pub total_bytes_out: u64,
    pub last_bytes_in: u64,
    pub last_bytes_out: u64,
    pub rate_in: f64,
    pub rate_out: f64,
    pub blocked_out: bool,
    pub blocked_in: bool,
    pub rule_out: Option<String>,
    pub rule_in: Option<String>,
    pub last_seen: Instant,
}

#[derive(Clone, Copy)]
pub struct BandwidthSample {
    pub time: f64,
    pub down: f64,
    pub up: f64,
}

#[derive(Clone, Debug)]
pub struct GraphEvent {
    pub time: f64,
    pub kind: String,
    pub label: String,
}

#[derive(Default)]
pub struct DiagStats {
    pub captured_packets: u64,
    pub captured_bytes: u64,
    pub dropped_packets: u64,
    pub pid_ok: u64,
    pub pid_fail: u64,
}

#[derive(Clone, Debug, Default)]
pub struct AppPeriodStat {
    pub name: String,
    pub bytes_in: u64,
    pub bytes_out: u64,
}

#[derive(Default, Clone, Copy)]
pub struct SysTotals {
    pub today_in: u64,
    pub today_out: u64,
    pub month_in: u64,
    pub month_out: u64,
    pub all_in: u64,
    pub all_out: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Period {
    Today,
    Week,
    Month,
    All,
}

impl Period {
    pub fn sql_where(self) -> &'static str {
        match self {
            Period::Today => "timestamp >= strftime('%s','now','localtime','start of day','utc')",
            Period::Week => "timestamp >= strftime('%s','now','-7 days')",
            Period::Month => "timestamp >= strftime('%s','now','localtime','start of month','utc')",
            Period::All => "1=1",
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Period::Today => "Today",
            Period::Week => "Week",
            Period::Month => "Month",
            Period::All => "All",
        }
    }
    pub fn from_str(s: &str) -> Self {
        match s {
            "Week" => Period::Week,
            "Month" => Period::Month,
            "All" => Period::All,
            _ => Period::Today,
        }
    }
}

pub struct DashboardState {
    pub processes: HashMap<u32, ProcessLiveStats>,
    pub bandwidth_history: Vec<BandwidthSample>,
    pub current_down_rate: f64,
    pub current_up_rate: f64,
    pub total_bytes_in: u64,
    pub total_bytes_out: u64,
    pub wan_bytes_in: u64,
    pub wan_bytes_out: u64,
    pub lan_bytes_in: u64,
    pub lan_bytes_out: u64,
    pub start_time: Instant,
    pub diag: DiagStats,
    pub selected_period: Period,
    pub period_by_name: HashMap<String, AppPeriodStat>,
    pub sys_totals: SysTotals,
    pub events: Vec<GraphEvent>,
    pub seen_paths: std::collections::HashSet<String>,
    pub alerted_apps: std::collections::HashSet<String>,
}

impl DashboardState {
    pub fn new() -> Self {
        Self {
            processes: HashMap::new(),
            bandwidth_history: Vec::with_capacity(300),
            current_down_rate: 0.0,
            current_up_rate: 0.0,
            total_bytes_in: 0,
            total_bytes_out: 0,
            wan_bytes_in: 0,
            wan_bytes_out: 0,
            lan_bytes_in: 0,
            lan_bytes_out: 0,
            start_time: Instant::now(),
            diag: DiagStats::default(),
            selected_period: Period::Today,
            period_by_name: HashMap::new(),
            sys_totals: SysTotals::default(),
            events: Vec::new(),
            seen_paths: std::collections::HashSet::new(),
            alerted_apps: std::collections::HashSet::new(),
        }
    }

    pub fn push_event(&mut self, kind: &str, label: &str) {
        // Unix timestamp so events line up with the x-axis of the history
        // graph (which is also unix seconds).
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();
        self.events.push(GraphEvent {
            time,
            kind: kind.to_string(),
            label: label.to_string(),
        });
        if self.events.len() > 500 {
            self.events.remove(0);
        }
    }
}

pub type SharedState = Arc<Mutex<DashboardState>>;
