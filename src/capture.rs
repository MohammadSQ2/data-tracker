use crate::pcap_dyn::{self, Capture, CaptureError};
use crate::{log, state::SharedState, RawPacket};
use crossbeam_channel::Sender;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Primary entry point for packet capture.
///
/// Prefers Npcap (Ethernet frames) when wpcap.dll is installed; otherwise
/// falls back to the built-in Windows raw socket capture, which needs no
/// third-party driver. Returns Err only when no capture method can start.
pub fn run_capture(tx: Sender<RawPacket>, shared: SharedState) -> anyhow::Result<()> {
    if pcap_dyn::is_available() {
        match run_npcap_capture(tx.clone(), shared.clone()) {
            NpcapOutcome::Streamed(result) => return result,
            NpcapOutcome::Unavailable(why) => {
                log(&format!(
                    "[Capture] {why}; falling back to Windows raw socket capture"
                ));
            }
        }
    } else {
        log(&format!(
            "[Capture] {}; using Windows raw socket capture (no Npcap needed)",
            pcap_dyn::unavailable_reason()
        ));
    }
    crate::rawcap::run_raw_capture(tx, shared)
}

enum NpcapOutcome {
    /// Npcap entered its read loop (this only returns when the loop ends).
    Streamed(anyhow::Result<()>),
    /// Npcap could not start capturing; the caller should fall back.
    Unavailable(String),
}

fn run_npcap_capture(tx: Sender<RawPacket>, shared: SharedState) -> NpcapOutcome {
    let devices = match pcap_dyn::list_devices() {
        Ok(d) => d,
        Err(e) => return NpcapOutcome::Unavailable(format!("device enumeration failed: {e}")),
    };
    log(&format!("[Capture] pcap found {} devices:", devices.len()));
    if devices.is_empty() {
        return NpcapOutcome::Unavailable("pcap returned no devices".to_string());
    }

    let args: Vec<String> = std::env::args().collect();
    let mut target: Option<&pcap_dyn::DeviceInfo> = None;

    if let Some(pos) = args.iter().position(|a| a == "--interface") {
        if let Some(want) = args.get(pos + 1) {
            target = devices.iter().find(|d| {
                d.name.eq_ignore_ascii_case(want) || d.description.eq_ignore_ascii_case(want)
            });
        }
    }
    if target.is_none() {
        target = devices.iter().find(|d| {
            let l = d.description.to_lowercase();
            (l.contains("wi-fi") || l.contains("wifi") || l.contains("wireless"))
                && !l.contains("direct")
                && !l.contains("virtual")
        });
    }
    if target.is_none() {
        target = devices
            .iter()
            .find(|d| d.description.to_lowercase().contains("tap-windows"));
    }
    if target.is_none() {
        target = devices.iter().find(|d| {
            let l = d.description.to_lowercase();
            !l.contains("loopback") && !l.contains("wan miniport")
        });
    }

    let device = match target {
        Some(d) => d.clone(),
        None => return NpcapOutcome::Unavailable("no suitable device found".to_string()),
    };
    log(&format!("[Capture] Selected: {:?}", device.description));

    let mut count: u64 = 0;
    let mut bytes: u64 = 0;
    let mut dropped: u64 = 0;
    let mut last_diag = Instant::now();
    let mut ever_streamed = false;

    // Outer loop = reconnect loop. If the NIC sleeps, the adapter is
    // re-plugged, or Npcap drops the handle, we reopen instead of dying.
    loop {
        let mut cap = match Capture::open(&device.name, 65535, true, 500, true) {
            Ok(c) => c,
            Err(CaptureError::Unavailable(msg)) => {
                return NpcapOutcome::Unavailable(msg);
            }
            Err(e) => {
                if !ever_streamed {
                    return NpcapOutcome::Unavailable(format!("open failed: {e}"));
                }
                log(&format!("[Capture] open failed, retrying in 2s: {e}"));
                std::thread::sleep(Duration::from_secs(2));
                continue;
            }
        };
        ever_streamed = true;

        #[allow(unused_assignments)]
        let mut reopen = false;
        loop {
            match cap.next_packet() {
                Ok(data) => {
                    count += 1;
                    bytes += data.len() as u64;
                    if last_diag.elapsed() > Duration::from_secs(1) {
                        let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
                        st.diag.captured_packets = count;
                        st.diag.captured_bytes = bytes;
                        st.diag.dropped_packets = dropped;
                        last_diag = Instant::now();
                    }
                    let ts = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs() as i64;
                    let packet = RawPacket {
                        data: data.to_vec(),
                        timestamp: ts,
                    };
                    if !crate::pipeline::try_send_packet(&tx, packet) {
                        dropped = dropped.saturating_add(1);
                    }
                }
                Err(CaptureError::Timeout) => continue,
                Err(e) => {
                    log(&format!(
                        "[Capture] stream interrupted ({e}), reconnecting..."
                    ));
                    reopen = true;
                    break;
                }
            }
        }
        if reopen {
            std::thread::sleep(Duration::from_secs(1));
        } else {
            break;
        }
    }
    NpcapOutcome::Streamed(Ok(()))
}
