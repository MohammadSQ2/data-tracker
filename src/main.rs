#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod blocked;
mod capture;
mod commands;
mod firewall;
mod icons;
mod network;
mod pcap_dyn;
mod pipeline;
mod process;
mod procinfo;
mod procpaths;
mod qos;
mod quota;
mod rawcap;
mod rules;
mod settings;
mod state;
mod storage;

use blocked::{BlockedStore, SharedBlocked};
use crossbeam_channel::bounded;
use procpaths::{ProcPathStore, SharedProcPaths};
use state::{BandwidthSample, DashboardState, SharedState, SysTotals};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::Mutex as StdMutex;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use sysinfo::{Pid, System};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, WindowEvent};

const VERSION: &str = "2.3.0";

pub struct RawPacket {
    pub data: Vec<u8>,
    pub timestamp: i64,
}

pub struct QuitFlag(AtomicBool);

pub fn log(msg: &str) {
    eprintln!("{}", msg);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("glasswire-rs.log")
    {
        let _ = writeln!(f, "{}", msg);
    }
}

fn is_admin() -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut token: HANDLE = 0;
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut returned: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut TOKEN_ELEVATION as *mut std::ffi::c_void,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        );
        CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
}

/// Second launches (double-click while the autostart copy sits in the tray,
/// or a duplicate logon task) must not open a second capture/database on the
/// same state files: bring the existing window up instead.
fn claim_single_instance() -> bool {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    let name: Vec<u16> = "Local\\DataTrackerSingleInstance"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let handle = CreateMutexW(std::ptr::null(), 1, name.as_ptr());
        if handle == 0 {
            return true;
        }
        GetLastError() != ERROR_ALREADY_EXISTS
    }
}

fn show_existing_window() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };
    let title: Vec<u16> = "Data Tracker"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if hwnd == 0 {
            return false;
        }
        ShowWindow(hwnd, SW_SHOW);
        ShowWindow(hwnd, SW_RESTORE);
        SetForegroundWindow(hwnd);
        true
    }
}

/// Start a second, elevated copy of ourselves (triggers the UAC prompt) when
/// launched without Administrator rights. Returns true if the elevated
/// instance was started.
fn relaunch_elevated() -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let dir = exe.parent().map(|d| d.to_path_buf());
    let wide = |s: &std::ffi::OsStr| -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    };
    let verb: Vec<u16> = "runas".encode_utf16().chain(std::iter::once(0)).collect();
    let exe_w = wide(exe.as_os_str());
    let dir_w = dir
        .as_deref()
        .map(|d| wide(d.as_os_str()))
        .unwrap_or_else(|| wide(std::ffi::OsStr::new("")));
    let params: Vec<String> = std::env::args()
        .skip(1)
        .map(|a| if a.contains(' ') { format!("\"{a}\"") } else { a })
        .collect();
    let params_w: Vec<u16> = params
        .join(" ")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        let r = ShellExecuteW(
            0,
            verb.as_ptr(),
            exe_w.as_ptr(),
            params_w.as_ptr(),
            dir_w.as_ptr(),
            SW_SHOWNORMAL,
        );
        r > 32
    }
}

fn show_error_box(title: &str, msg: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONERROR, MB_OK, MB_SETFOREGROUND,
    };
    let text: Vec<u16> = msg.encode_utf16().chain(std::iter::once(0)).collect();
    let caption: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        MessageBoxW(
            0,
            text.as_ptr(),
            caption.as_ptr(),
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
        );
    }
}

// Creates "Data Tracker.lnk" on the current user's Desktop pointing at this executable.
// Uses WScript.Shell through a hidden PowerShell process so Windows resolves the real
// Desktop folder itself (OneDrive-redirected desktops included).
#[cfg(windows)]
fn create_desktop_shortcut_impl() -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let exe = std::env::current_exe()
        .map_err(|e| format!("cannot resolve executable path: {e}"))?;
    let exe_str = exe.to_string_lossy().replace('\'', "''");
    let workdir = exe
        .parent()
        .map(|p| p.to_string_lossy().replace('\'', "''"))
        .unwrap_or_default();
    let script = format!(
        "$ErrorActionPreference='Stop'; \
         [Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false); \
         $ws=New-Object -ComObject WScript.Shell; \
         $desk=[Environment]::GetFolderPath('Desktop'); \
         if (-not (Test-Path -LiteralPath $desk)) {{ throw 'Desktop folder not found' }}; \
         $lnk=Join-Path $desk 'Data Tracker.lnk'; \
         $sc=$ws.CreateShortcut($lnk); \
         $sc.TargetPath='{exe}'; \
         $sc.WorkingDirectory='{wd}'; \
         $sc.IconLocation='{exe},0'; \
         $sc.Description='Data Tracker - Windows network traffic monitor'; \
         $sc.Save(); \
         Write-Output $lnk",
        exe = exe_str,
        wd = workdir
    );
    let out = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("cannot start PowerShell: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "PowerShell failed to create the shortcut".to_string()
        } else {
            err
        });
    }
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if path.is_empty() {
        return Err("shortcut path was not returned".to_string());
    }
    Ok(path)
}

#[cfg(not(windows))]
fn create_desktop_shortcut_impl() -> Result<String, String> {
    Err("desktop shortcuts are supported on Windows only".to_string())
}

#[tauri::command]
fn create_desktop_shortcut() -> Result<String, String> {
    create_desktop_shortcut_impl()
}

fn spawn_sampler(shared: SharedState) {
    thread::spawn(move || {
        let mut last = Instant::now();
        loop {
            thread::sleep(Duration::from_millis(250));
            let now = Instant::now();
            let elapsed = now.duration_since(last).as_secs_f64();
            if elapsed <= 0.0 {
                continue;
            }
            last = now;

            let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
            let mut ti = 0.0;
            let mut to = 0.0;
            for p in st.processes.values_mut() {
                let di = p.total_bytes_in.saturating_sub(p.last_bytes_in);
                let do_ = p.total_bytes_out.saturating_sub(p.last_bytes_out);
                p.rate_in = di as f64 / elapsed;
                p.rate_out = do_ as f64 / elapsed;
                p.last_bytes_in = p.total_bytes_in;
                p.last_bytes_out = p.total_bytes_out;
                ti += p.rate_in;
                to += p.rate_out;
            }
            st.current_down_rate = ti;
            st.current_up_rate = to;
            let t = st.start_time.elapsed().as_secs_f64();
            st.bandwidth_history.push(BandwidthSample {
                time: t,
                down: ti,
                up: to,
            });
            if st.bandwidth_history.len() > 1200 {
                st.bandwidth_history.remove(0);
            }
        }
    });
}

fn spawn_pruner(shared: SharedState) {
    thread::spawn(move || {
        let mut sys = System::new();
        loop {
            thread::sleep(Duration::from_secs(5));
            sys.refresh_processes();
            let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
            let before = st.processes.len();
            st.processes
                .retain(|pid, _| sys.process(Pid::from_u32(*pid)).is_some());
            let after = st.processes.len();
            if before != after {
                log(&format!(
                    "[Pruner] removed {} exited processes ({} remain)",
                    before - after,
                    after
                ));
            }
        }
    });
}

fn spawn_sqlite_updater(
    shared: SharedState,
    settings: settings::SharedSettings,
    quota_tracker: quota::SharedQuotaTracker,
) {
    thread::spawn(move || {
        // The period totals used to reopen traffic.db and rerun four aggregate
        // queries (three of them full-table scans) every 2 s, even when nothing
        // had been written — that is a permanent CPU and disk tax while the app
        // just sits on the tray. Now: one long-lived connection, and recompute
        // only when the table's max rowid (or the selected period) changes.
        let mut conn: Option<rusqlite::Connection> = None;
        let mut last_computed: Option<(i64, state::Period)> = None;
        loop {
            let period = {
                let st = shared.lock().unwrap_or_else(|e| e.into_inner());
                st.selected_period
            };

            if conn.is_none() {
                match rusqlite::Connection::open("traffic.db") {
                    Ok(c) => {
                        let _ = c.busy_timeout(Duration::from_millis(1000));
                        conn = Some(c);
                    }
                    Err(_) => {
                        thread::sleep(Duration::from_secs(1));
                        continue;
                    }
                }
            }
            let Some(c) = conn.as_ref() else {
                thread::sleep(Duration::from_secs(1));
                continue;
            };

            // MAX(rowid) is a b-tree lookup, not a scan: cheap enough to poll.
            let max_rowid: Option<i64> = c
                .query_row("SELECT COALESCE(MAX(rowid), 0) FROM traffic", [], |r| {
                    r.get::<_, i64>(0)
                })
                .ok();
            let Some(max_rowid) = max_rowid else {
                conn = None; // reopen on the next tick
                thread::sleep(Duration::from_millis(500));
                continue;
            };

            if last_computed != Some((max_rowid, period)) {
                last_computed = Some((max_rowid, period));

                // Aggregate by app name (not pid): the same program gets a new
                // pid after every restart, so pid-keyed totals lost earlier
                // traffic — and the app list was empty until live packets
                // arrived. Name-keyed totals let the UI show every app that
                // used the network in the selected period right after launch.
                let rows = storage::query_per_process_name(c, period).unwrap_or_default();
                let mut by_name: std::collections::HashMap<String, state::AppPeriodStat> =
                    std::collections::HashMap::new();
                for (name, bi, bo) in rows {
                    let entry = by_name
                        .entry(name.to_lowercase())
                        .or_insert_with(|| state::AppPeriodStat {
                            name: name.clone(),
                            bytes_in: 0,
                            bytes_out: 0,
                        });
                    entry.bytes_in += bi;
                    entry.bytes_out += bo;
                }

                let t = storage::query_total(c, state::Period::Today).unwrap_or((0, 0));
                let m = storage::query_total(c, state::Period::Month).unwrap_or((0, 0));
                let a = storage::query_total(c, state::Period::All).unwrap_or((0, 0));
                let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
                st.period_by_name = by_name;
                st.sys_totals = SysTotals {
                    today_in: t.0,
                    today_out: t.1,
                    month_in: m.0,
                    month_out: m.1,
                    all_in: a.0,
                    all_out: a.1,
                };
            }

            // Quota alerts are evaluated every tick (cheap in-memory compares)
            // so changing a quota in Settings takes effect within a second.
            let day_key: String = c
                .query_row("SELECT date('now','localtime')", [], |r| r.get(0))
                .unwrap_or_default();
            let month_key: String = c
                .query_row("SELECT strftime('%Y-%m','now','localtime')", [], |r| r.get(0))
                .unwrap_or_default();
            quota::evaluate(&shared, &settings, &quota_tracker, &day_key, &month_key);

            // 1 s: cheap MAX(rowid) check, and makes a period switch in the UI
            // reflect in the process table almost immediately.
            thread::sleep(Duration::from_secs(1));
        }
    });
}

fn spawn_blocked_last_seen(blocked: SharedBlocked, shared: SharedState) {
    thread::spawn(move || loop {
        thread::sleep(Duration::from_secs(30));
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        let active_paths: std::collections::HashSet<String> = {
            let st = shared.lock().unwrap_or_else(|e| e.into_inner());
            st.processes
                .values()
                .filter_map(|p| p.path.clone())
                .map(|p| p.to_lowercase())
                .collect()
        };
        let mut b = blocked.lock().unwrap_or_else(|e| e.into_inner());
        let mut changed = false;
        for entry in b.data.paths.values_mut() {
            if active_paths.contains(&entry.path.to_lowercase()) && now - entry.last_seen > 60 {
                entry.last_seen = now;
                changed = true;
            }
        }
        if changed {
            b.save();
        }
    });
}

/// Shrink/center the main window so it always fits the monitor's work area.
/// Window sizes are logical pixels: on a 125%-scaled 1920x1080 laptop screen
/// the requested 1280x850 is larger than the 1229x691 logical desktop, which
/// pushed the right-hand controls and bottom bar off-screen.
fn fit_main_window_to_monitor(app: &tauri::App) {
    let Some(w) = app.get_webview_window("main") else {
        return;
    };
    let monitor = match w.current_monitor() {
        Ok(Some(m)) => Some(m),
        _ => w.primary_monitor().ok().flatten(),
    };
    let Some(monitor) = monitor else {
        return;
    };
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let avail_w = area.size.width as f64 / scale;
    let avail_h = area.size.height as f64 / scale;
    let target_w = (avail_w - 24.0).clamp(900.0, 1280.0);
    let target_h = (avail_h - 48.0).clamp(600.0, 850.0);
    log(&format!(
        "[Window] work area {:.0}x{:.0} logical -> main window {:.0}x{:.0}",
        avail_w, avail_h, target_w, target_h
    ));
    let _ = w.set_size(tauri::LogicalSize::new(target_w, target_h));
    let _ = w.center();
}

fn place_mini_window(app: &tauri::App) {
    let Some(mini) = app.get_webview_window("mini") else {
        return;
    };
    let Ok(Some(monitor)) = mini.primary_monitor() else {
        return;
    };
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let win_w = (300.0 * scale).round() as i32;
    let win_h = (160.0 * scale).round() as i32;
    let margin = (20.0 * scale).round() as i32;
    let x = area.position.x + area.size.width as i32 - win_w - margin;
    let y = area.position.y + area.size.height as i32 - win_h - margin;
    log(&format!(
        "[Mini] placing at ({},{}) size {}x{}",
        x, y, win_w, win_h
    ));
    let _ = mini.set_position(tauri::PhysicalPosition::new(x, y));
}

fn reapply_persistent_blocks(blocked_state: &SharedBlocked) {
    let guard = blocked_state.lock().unwrap_or_else(|e| e.into_inner());
    let mut count = 0;
    for entry in guard.data.paths.values() {
        if entry.inbound.is_some() {
            if firewall::block_inbound(&entry.path).is_ok() {
                count += 1;
            }
        }
        if entry.outbound.is_some() {
            if firewall::block_outbound(&entry.path).is_ok() {
                count += 1;
            }
        }
    }
    if count > 0 {
        log(&format!(
            "[Blocked] re-applied {} persistent firewall rules",
            count
        ));
    }
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "Show Data Tracker", true, None::<&str>)?;
    let mini_item = MenuItem::with_id(app, "mini", "Toggle Mini Graph", true, None::<&str>)?;
    let block_all_item =
        MenuItem::with_id(app, "block_all", "Toggle Block All", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;

    let menu = Menu::with_items(
        app,
        &[
            &show_item,
            &sep1,
            &block_all_item,
            &mini_item,
            &sep2,
            &quit_item,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id("glasswire-tray")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip("Data Tracker")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main_window(app),
            "mini" => {
                if let Some(w) = app.get_webview_window("mini") {
                    let visible = w.is_visible().unwrap_or(false);
                    let _ = if visible { w.hide() } else { w.show() };
                }
            }
            "block_all" => {
                let current = firewall::get_block_all_status();
                match firewall::set_block_all(!current) {
                    Ok(()) => log(&format!("[Tray] Block All toggled to {}", !current)),
                    Err(error) => log(&format!("[Tray] failed to toggle Block All: {error:#}")),
                }
            }
            "quit" => {
                let flag = app.state::<QuitFlag>();
                flag.0.store(true, Ordering::SeqCst);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    log("[Tray] tray icon installed");
    Ok(())
}

fn main() {
    // Headless flags run before single-instance and the Administrator check so
    // they work without touching the running app, the state files or UAC:
    //   DataTracker.exe --version           -> "Data Tracker 2.3.0"
    //   DataTracker.exe --create-shortcut   -> creates "Data Tracker.lnk" on the Desktop
    let args: Vec<String> = std::env::args().collect();
    if args.iter().skip(1).any(|a| a == "--version") {
        println!("Data Tracker {}", VERSION);
        return;
    }
    if args.iter().skip(1).any(|a| a == "--create-shortcut") {
        match create_desktop_shortcut_impl() {
            Ok(path) => println!("{}", path),
            Err(e) => {
                eprintln!("{}", e);
                std::process::exit(1);
            }
        }
        return;
    }

    // All state files (traffic.db, rules.json, logs…) live next to the exe.
    // Without this, launching from Task Scheduler or a shortcut with a
    // different working directory silently creates a second empty database.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let _ = std::env::set_current_dir(dir);
        }
    }

    if !claim_single_instance() {
        show_existing_window();
        return;
    }

    let _ = std::fs::write("glasswire-rs.log", "");
    // Release builds have no console (windows_subsystem = "windows"), so a
    // panic anywhere in a thread would otherwise vanish silently.
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("[PANIC] {info}");
        eprintln!("{msg}");
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open("glasswire-rs.log")
        {
            let _ = writeln!(f, "{msg}");
        }
    }));
    log("=== Data Tracker started ===");

    if !is_admin() {
        log("[Start] Not elevated — requesting elevation via UAC");
        if relaunch_elevated() {
            return;
        }
        let msg = "Data Tracker needs Administrator privileges to capture network traffic.\n\nRight-click the program and choose \"Run as administrator\".";
        log("ERROR: Not running as Administrator!");
        show_error_box("Data Tracker", msg);
        return;
    }

    let start_hidden = std::env::args().any(|a| a == "--autostart");
    log(&format!("[Start] --autostart = {}", start_hidden));

    let shared: SharedState = Arc::new(Mutex::new(DashboardState::new()));
    let rules_state: commands::RulesState = Arc::new(StdMutex::new(rules::RulesStore::load(
        std::path::PathBuf::from("rules.json"),
    )));
    let blocked_state: SharedBlocked = Arc::new(Mutex::new(BlockedStore::load(
        std::path::PathBuf::from("blocked.json"),
    )));
    let procpaths_state: SharedProcPaths = Arc::new(Mutex::new(ProcPathStore::load(
        std::path::PathBuf::from("procpaths.json"),
    )));
    let settings_state: settings::SharedSettings = Arc::new(Mutex::new(
        settings::SettingsStore::load(std::path::PathBuf::from("settings.json")),
    ));
    let qos_state: qos::SharedQos = Arc::new(Mutex::new(qos::QosStore::load(
        std::path::PathBuf::from("qos.json"),
    )));
    let quota_state: quota::SharedQuotaTracker = Arc::new(Mutex::new(quota::QuotaTracker::load(
        std::path::PathBuf::from("quota_alerts.json"),
    )));

    // Wi-Fi / network profile tracking — starts immediately.
    let ssid_state: network::SharedSsid = Arc::new(Mutex::new(String::from("Unknown")));
    network::start_ssid_monitor(ssid_state.clone());

    // ============================================================
    // PRIORITY 1 — capture first so no packets are lost while
    // firewall setup (PowerShell, 2-5 sec) runs afterwards.
    // ============================================================
    let (raw_tx, raw_rx) = pipeline::raw_packet_queue();
    let (record_tx, record_rx) = bounded::<storage::TrafficRecord>(10_000);

    // ---------------------------------------------------------------
    // Keep-alive anchors for the pipeline.
    //
    // If capture cannot start (Npcap missing, no NIC, permission denied)
    // `run_capture` returns immediately and drops its `raw_tx`. That
    // disconnects `raw_rx`, so `run_processor` breaks out of its loop and
    // drops `record_tx`, which disconnects `record_rx`, so `run_storage`
    // flushes and returns. With every background thread gone the Tauri
    // event loop has nothing left to do and the app exits on its own.
    //
    // Holding one extra Sender of each channel keeps the two consumer
    // threads parked in `recv_timeout` for the life of the process, so the
    // UI stays usable and capture can be retried without a restart. The
    // bounded queues cap memory if packet processing or SQLite falls behind.
    // ---------------------------------------------------------------
    let _raw_keepalive = raw_tx.clone();
    let _record_keepalive = record_tx.clone();

    let shared_capture = shared.clone();
    thread::spawn(move || match capture::run_capture(raw_tx, shared_capture) {
        Ok(()) => log("[Capture] exited"),
        Err(e) => log(&format!("[Capture] FATAL: {e:#}")),
    });

    let shared_processor = shared.clone();
    let blocked_for_processor = blocked_state.clone();
    let procpaths_for_processor = procpaths_state.clone();
    let ssid_for_processor = ssid_state.clone();
    thread::spawn(move || {
        process::run_processor(
            raw_rx,
            record_tx,
            shared_processor,
            blocked_for_processor,
            procpaths_for_processor,
            ssid_for_processor,
        )
    });

    thread::spawn(move || match storage::run_storage(record_rx) {
        Ok(()) => log("[Storage] exited"),
        Err(e) => log(&format!("[Storage] FATAL: {e:#}")),
    });

    // ============================================================
    // PRIORITY 2 — firewall + cleanup run in the background so the
    // window paints immediately instead of waiting on PowerShell.
    // ============================================================
    {
        let rules_bg = rules_state.clone();
        let blocked_bg = blocked_state.clone();
        let shared_bg = shared.clone();
        let settings_bg = settings_state.clone();
        let qos_bg = qos_state.clone();
        thread::spawn(move || {
            {
                let s = rules_bg.lock().unwrap_or_else(|e| e.into_inner());
                firewall::apply_all(&s);
            }
            {
                // ActiveStore QoS policies are wiped by a reboot and may be
                // stale after a crash: drop every GWRS-QOS-* policy and rebuild
                // the persisted rules.
                let entries: Vec<qos::QosEntry> = {
                    let q = qos_bg.lock().unwrap_or_else(|e| e.into_inner());
                    q.data.apps.values().cloned().collect()
                };
                if let Err(e) = qos::run_ps(&qos::apply_all_script(&entries)) {
                    log(&format!("[QoS] failed to apply startup policies: {e}"));
                } else if !entries.is_empty() {
                    log(&format!("[QoS] re-applied {} policy store(s)", entries.len()));
                }
            }
            {
                let n = commands::purge_protected_blocks(&blocked_bg);
                if n > 0 {
                    log(&format!(
                        "[Blocked] purged {} protected entries from blocked.json",
                        n
                    ));
                }
            }
            reapply_persistent_blocks(&blocked_bg);
            {
                let s = settings_bg
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .data
                    .clone();
                let events = commands::run_cleanup_impl(&shared_bg, &blocked_bg, &s);
                if !events.is_empty() {
                    log(&format!(
                        "[Cleanup] removed {} apps on startup",
                        events.len()
                    ));
                    let mut r = rules_bg.lock().unwrap_or_else(|e| e.into_inner());
                    if let Err(e) = r.log_cleanup(events) {
                        log(&format!("[Cleanup] failed to persist cleanup log: {e}"));
                    }
                }
            }
        });
    }

    spawn_sampler(shared.clone());
    spawn_pruner(shared.clone());
    spawn_sqlite_updater(
        shared.clone(),
        settings_state.clone(),
        quota_state.clone(),
    );
    qos::spawn_priority_worker(shared.clone(), qos_state.clone());
    spawn_blocked_last_seen(blocked_state.clone(), shared.clone());
    {
        let settings_bg = settings_state.clone();
        thread::spawn(move || commands::ensure_autostart_task(&settings_bg));
    }

    tauri::Builder::default()
        .manage(shared)
        .manage(rules_state)
        .manage(blocked_state)
        .manage(procpaths_state)
        .manage(settings_state)
        .manage(qos_state)
        .manage(quota_state)
        .manage(ssid_state)
        .manage(QuitFlag(AtomicBool::new(false)))
        .setup(move |app| {
            fit_main_window_to_monitor(app);
            place_mini_window(app);
            setup_tray(app)?;

            if !start_hidden {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            } else {
                log("[Start] Launching hidden (Task Scheduler mode)");
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing either window (main's X, Alt+F4 on the mini graph) only
            // hides it: capture, firewall rules and the tray keep running in
            // the background. Only the tray's Quit item really exits.
            if let WindowEvent::CloseRequested { api, .. } = event {
                let flag = window.state::<QuitFlag>();
                if !flag.0.load(Ordering::SeqCst) {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::set_period,
            commands::block_process,
            commands::unblock_process,
            commands::unblock_path,
            commands::bulk_action,
            commands::list_quick_blocks,
            commands::list_all_processes,
            commands::list_protect_apps,
            commands::get_process_info,
            commands::open_file_location_cmd,
            commands::get_icons_for_names,
            commands::get_process_detail,
            commands::get_history,
            commands::get_history_day,
            commands::get_history_day_ssids,
            commands::get_history_day_processes,
            commands::get_days_with_data,
            commands::list_rules,
            commands::add_rule,
            commands::delete_rule,
            commands::toggle_rule,
            commands::reapply_rules,
            commands::list_groups,
            commands::add_group,
            commands::delete_group,
            commands::get_blocklist,
            commands::set_blocklist,
            commands::kill_process_cmd,
            commands::set_block_all,
            commands::get_block_all_status,
            commands::get_scanned_devices,
            commands::get_history_graph,
            commands::get_mini_data,
            commands::get_mini_mode,
            commands::set_mini_mode,
            commands::get_history_daily_graph,
            commands::get_settings,
            commands::set_setting,
            commands::get_app_qos,
            commands::set_app_qos,
            commands::get_live_connections,
            commands::get_quota_status,
            commands::send_test_email,
            commands::list_profiles,
            commands::save_profile,
            commands::switch_profile,
            commands::delete_profile,
            commands::get_cleanup_log,
            commands::run_cleanup_now,
            commands::list_firewall_rules,
            commands::remove_firewall_rule,
            commands::list_ssids,
            commands::get_ssid_profiles,
            commands::get_ssid_summary,
            commands::get_ssid_daily,
            commands::get_ssid_processes_cmd,
            commands::diagnose_ssid,
            commands::get_autostart_status,
            commands::set_autostart,
            commands::clear_traffic_history,
            create_desktop_shortcut
        ])
        .run(tauri::generate_context!())
        .expect("tauri error");
}
