// src/network.rs
use crate::log;
use serde::Serialize;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Serialize, Clone)]
pub struct DeviceInfo {
    pub ip: String,
    pub mac: String,
    pub name: String,
    pub vendor: String,
}

pub fn scan_network() -> Vec<DeviceInfo> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let mut devices = Vec::new();
    if let Ok(output) = Command::new("arp")
        .arg("-a")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        let text = String::from_utf8_lossy(&output.stdout);
        for line in text.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 3 && parts[0].contains('.') && parts[1].contains('-') {
                let ip = parts[0].to_string();
                let mac = parts[1].to_string();
                if mac == "ff-ff-ff-ff-ff-ff" || mac.starts_with("01-00-5e") {
                    continue;
                }
                let vendor = if ip.ends_with(".1") {
                    "Router".to_string()
                } else if mac.starts_with("00-1A") || mac.starts_with("00-50") {
                    "Apple Device".to_string()
                } else {
                    "Unknown".to_string()
                };
                devices.push(DeviceInfo {
                    ip: ip.clone(),
                    mac: mac.clone(),
                    name: vendor.clone(),
                    vendor,
                });
            }
        }
    }
    devices
}

pub type SharedSsid = Arc<Mutex<String>>;

pub fn start_ssid_monitor(shared_ssid: SharedSsid) {
    thread::spawn(move || {
        let mut current = String::from("Unknown");
        // Non-Wi-Fi lookups shell out to PowerShell and cost ~1 s; cache them
        // and only refresh occasionally so Wi-Fi polling stays fast.
        let mut slow_cache: Option<(std::time::Instant, String)> = None;

        loop {
            let next = detect_fast(&mut slow_cache);
            if next != current {
                log(&format!("[SSID] Now connected: {:?}", next));
                current = next.clone();
                if let Ok(mut s) = shared_ssid.lock() {
                    *s = next;
                }
            }
            thread::sleep(Duration::from_millis(1500));
        }
    });
}

fn detect_fast(slow_cache: &mut Option<(std::time::Instant, String)>) -> String {
    if let Some(ssid) = wlan_current_ssid() {
        // Wi-Fi is up: any cached wired/offline name is stale.
        *slow_cache = None;
        return ssid;
    }
    if let Some((at, ref name)) = slow_cache {
        if at.elapsed() < Duration::from_secs(8) {
            return name.clone();
        }
    }
    let name = get_current_ssid();
    *slow_cache = Some((std::time::Instant::now(), name.clone()));
    name
}

/// Reads the currently associated Wi-Fi SSID straight from the WLAN API.
/// Returns `None` when no wireless interface is connected.
fn wlan_current_ssid() -> Option<String> {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::NetworkManagement::WiFi::*;

    unsafe {
        let mut negotiated: u32 = 0;
        let mut handle: HANDLE = 0;
        if WlanOpenHandle(2, std::ptr::null(), &mut negotiated, &mut handle) != 0 {
            return None;
        }
        let mut result: Option<String> = None;
        let mut list_ptr: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        if WlanEnumInterfaces(handle, std::ptr::null(), &mut list_ptr) == 0
            && !list_ptr.is_null()
        {
            let list = &*list_ptr;
            let count = list.dwNumberOfItems as usize;
            let infos = std::slice::from_raw_parts(list.InterfaceInfo.as_ptr(), count);
            for info in infos {
                if info.isState != wlan_interface_state_connected {
                    continue;
                }
                let mut data_size: u32 = 0;
                let mut data: *mut c_void = std::ptr::null_mut();
                let mut opcode_type: WLAN_OPCODE_VALUE_TYPE = 0;
                let rc = WlanQueryInterface(
                    handle,
                    &info.InterfaceGuid,
                    wlan_intf_opcode_current_connection,
                    std::ptr::null(),
                    &mut data_size,
                    &mut data,
                    &mut opcode_type,
                );
                if rc != 0 || data.is_null() {
                    continue;
                }
                if (data_size as usize) >= std::mem::size_of::<WLAN_CONNECTION_ATTRIBUTES>() {
                    let attrs = &*(data as *const WLAN_CONNECTION_ATTRIBUTES);
                    let profile_len = attrs
                        .strProfileName
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(attrs.strProfileName.len());
                    let profile = String::from_utf16_lossy(&attrs.strProfileName[..profile_len])
                        .trim()
                        .to_string();
                    let raw = &attrs.wlanAssociationAttributes.dot11Ssid;
                    let len = (raw.uSSIDLength as usize).min(raw.ucSSID.len());
                    let ssid = String::from_utf8_lossy(&raw.ucSSID[..len])
                        .trim()
                        .to_string();
                    // The profile name is what Windows shows and matches the
                    // name the PowerShell path used before; the raw SSID covers
                    // temporary connections that have no saved profile.
                    let name = if !profile.is_empty() { profile } else { ssid };
                    if !name.is_empty() {
                        result = Some(name);
                    }
                }
                WlanFreeMemory(data);
                if result.is_some() {
                    break;
                }
            }
            WlanFreeMemory(list_ptr as *const c_void);
        }
        WlanCloseHandle(handle, std::ptr::null());
        result
    }
}

fn get_current_ssid() -> String {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let ps = r#"
$ErrorActionPreference = 'SilentlyContinue'
$profiles = Get-NetConnectionProfile
if (-not $profiles) { exit }
$wifi = $profiles | Where-Object { $_.InterfaceAlias -match 'Wi-?Fi|Wireless|WLAN' } | Select-Object -First 1
if ($wifi -and $wifi.Name) { Write-Output "W|$($wifi.Name)"; exit }
$eth  = $profiles | Where-Object { $_.InterfaceAlias -match 'Ethernet|LAN' } | Select-Object -First 1
if ($eth -and $eth.Name) { Write-Output "E|$($eth.Name)"; exit }
$any  = $profiles | Select-Object -First 1
if ($any -and $any.Name) { Write-Output "O|$($any.Name)"; exit }
"#;

    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            ps,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    if let Ok(o) = out {
        let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
        if !s.is_empty() {
            if let Some((_kind, name)) = s.split_once('|') {
                let name = name.trim().to_string();
                if !name.is_empty() {
                    return name;
                }
            } else {
                return s;
            }
        }
    }

    // Fallback: netsh wlan
    let out = Command::new("netsh")
        .args(["wlan", "show", "interfaces"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    if let Ok(o) = out {
        let s = String::from_utf8_lossy(&o.stdout);
        let mut connected = false;
        let mut ssid = String::new();
        for line in s.lines() {
            let t = line.trim();
            let lower = t.to_lowercase();
            if lower.starts_with("state") && lower.contains("connected") {
                connected = true;
            }
            if t.starts_with("SSID") && !t.starts_with("BSSID") {
                if let Some(pos) = t.find(':') {
                    ssid = t[pos + 1..].trim().to_string();
                }
            }
        }
        if connected && !ssid.is_empty() {
            return ssid;
        }
    }

    "Offline / Disconnected".to_string()
}
