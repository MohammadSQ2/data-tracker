use crate::settings::{Settings, SharedSettings};
use crate::state::SharedState;
use lettre::message::{header::ContentType, Mailbox};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{Message, SmtpTransport, Transport};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct QuotaAlertState {
    #[serde(default)]
    pub day_key: String,
    #[serde(default)]
    pub day_level: u32,
    #[serde(default)]
    pub month_key: String,
    #[serde(default)]
    pub month_level: u32,
}

pub struct QuotaTracker {
    pub data: QuotaAlertState,
    pub path: PathBuf,
}

pub type SharedQuotaTracker = Arc<Mutex<QuotaTracker>>;

impl QuotaTracker {
    pub fn load(path: PathBuf) -> Self {
        let raw = fs::read_to_string(&path).unwrap_or_default();
        let content = raw.trim_start_matches('\u{feff}');
        let data = if content.trim().is_empty() {
            QuotaAlertState::default()
        } else {
            serde_json::from_str::<QuotaAlertState>(content).unwrap_or_default()
        };
        Self { data, path }
    }

    pub fn save(&self) {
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
    }
}

pub fn quota_bytes(gb: f64) -> u64 {
    if !gb.is_finite() || gb <= 0.0 {
        0
    } else {
        (gb * GIB) as u64
    }
}

/// 0 = ok, 1 = warning threshold reached, 2 = quota exceeded.
pub fn level_for(used: u64, quota_bytes: u64, warn_pct: u32) -> u32 {
    if quota_bytes == 0 {
        return 0;
    }
    if used >= quota_bytes {
        2
    } else {
        let pct = warn_pct.clamp(1, 99) as f64;
        if (used as f64) * 100.0 >= (quota_bytes as f64) * pct {
            1
        } else {
            0
        }
    }
}

pub fn fmt_gb(bytes: u64) -> String {
    let gb = bytes as f64 / GIB;
    if gb >= 100.0 {
        format!("{:.1} GB", gb)
    } else {
        format!("{:.2} GB", gb)
    }
}

fn fmt_pct(used: u64, quota: u64) -> String {
    if quota == 0 {
        return "0%".to_string();
    }
    format!("{:.0}%", (used as f64 / quota as f64) * 100.0)
}

/// Compares today's / this month's usage against the configured quotas and
/// emits an event (plus an optional email) when a threshold is newly crossed.
pub fn evaluate(
    shared: &SharedState,
    settings: &SharedSettings,
    tracker: &SharedQuotaTracker,
    day_key: &str,
    month_key: &str,
) {
    if day_key.is_empty() || month_key.is_empty() {
        return;
    }
    let s = settings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .data
        .clone();
    let (today, month) = {
        let st = shared.lock().unwrap_or_else(|e| e.into_inner());
        (
            st.sys_totals.today_in.saturating_add(st.sys_totals.today_out),
            st.sys_totals.month_in.saturating_add(st.sys_totals.month_out),
        )
    };
    let dq = quota_bytes(s.quota_daily_gb);
    let mq = quota_bytes(s.quota_monthly_gb);
    let dl = level_for(today, dq, s.quota_alert_pct);
    let ml = level_for(month, mq, s.quota_alert_pct);

    let mut events: Vec<String> = Vec::new();
    {
        let mut t = tracker.lock().unwrap_or_else(|e| e.into_inner());
        let mut changed = false;
        if t.data.day_key != day_key {
            t.data.day_key = day_key.to_string();
            t.data.day_level = 0;
            changed = true;
        }
        if t.data.month_key != month_key {
            t.data.month_key = month_key.to_string();
            t.data.month_level = 0;
            changed = true;
        }
        if dl > t.data.day_level {
            t.data.day_level = dl;
            changed = true;
            events.push(if dl >= 2 {
                format!(
                    "Daily quota exceeded: {} of {} used today ({})",
                    fmt_gb(today),
                    fmt_gb(dq),
                    fmt_pct(today, dq)
                )
            } else {
                format!(
                    "Daily quota warning: {} of {} used today ({})",
                    fmt_gb(today),
                    fmt_gb(dq),
                    fmt_pct(today, dq)
                )
            });
        } else if dl < t.data.day_level {
            t.data.day_level = dl;
            changed = true;
        }
        if ml > t.data.month_level {
            t.data.month_level = ml;
            changed = true;
            events.push(if ml >= 2 {
                format!(
                    "Monthly quota exceeded: {} of {} used this month ({})",
                    fmt_gb(month),
                    fmt_gb(mq),
                    fmt_pct(month, mq)
                )
            } else {
                format!(
                    "Monthly quota warning: {} of {} used this month ({})",
                    fmt_gb(month),
                    fmt_gb(mq),
                    fmt_pct(month, mq)
                )
            });
        } else if ml < t.data.month_level {
            t.data.month_level = ml;
            changed = true;
        }
        if changed {
            t.save();
        }
    }

    if events.is_empty() {
        return;
    }
    {
        let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
        for e in &events {
            st.push_event("quota", e);
        }
    }
    crate::log(&format!("[Quota] {}", events.join(" | ")));

    if s.quota_email_enabled && !s.smtp_host.trim().is_empty() && !s.quota_email_to.trim().is_empty()
    {
        let s2 = s.clone();
        let body = format!(
            "Data Tracker usage alert ({})\n\n{}\n\nToday: {} of {} used\nThis month: {} of {} used\n",
            day_key,
            events.join("\n"),
            fmt_gb(today),
            if dq > 0 { fmt_gb(dq) } else { "no quota".into() },
            fmt_gb(month),
            if mq > 0 { fmt_gb(mq) } else { "no quota".into() },
        );
        std::thread::spawn(move || {
            if let Err(e) = send_email(&s2, "Data Tracker quota alert", &body) {
                crate::log(&format!("[Quota] email alert failed: {e}"));
            } else {
                crate::log("[Quota] email alert sent");
            }
        });
    }
}

pub fn send_email(s: &Settings, subject: &str, body: &str) -> Result<(), String> {
    let host = s.smtp_host.trim();
    if host.is_empty() {
        return Err("SMTP host is not configured".to_string());
    }
    let to_raw = s.quota_email_to.trim();
    if to_raw.is_empty() {
        return Err("Recipient (To) is empty".to_string());
    }
    let port = if s.smtp_port == 0 { 587 } else { s.smtp_port };
    let from = if s.smtp_from.trim().is_empty() {
        s.smtp_user.trim()
    } else {
        s.smtp_from.trim()
    };
    if from.is_empty() {
        return Err("From address is empty".to_string());
    }
    let from_mb: Mailbox = from
        .parse()
        .map_err(|e| format!("invalid From address '{from}': {e}"))?;
    let mut builder = Message::builder().from(from_mb).subject(subject);
    let mut recipients = 0;
    for part in to_raw.split(|c| c == ',' || c == ';') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let mb: Mailbox = part
            .parse()
            .map_err(|e| format!("invalid To address '{part}': {e}"))?;
        builder = builder.to(mb);
        recipients += 1;
    }
    if recipients == 0 {
        return Err("Recipient (To) is empty".to_string());
    }
    let email = builder
        .header(ContentType::TEXT_PLAIN)
        .body(body.to_string())
        .map_err(|e| format!("failed to build email: {e}"))?;

    let mut tb = if port == 465 {
        SmtpTransport::relay(host)
    } else {
        SmtpTransport::starttls_relay(host)
    }
    .map_err(|e| format!("SMTP error: {e}"))?;
    tb = tb.port(port).timeout(Some(Duration::from_secs(20)));
    if !s.smtp_user.trim().is_empty() {
        tb = tb.credentials(Credentials::new(
            s.smtp_user.trim().to_string(),
            s.smtp_pass.clone(),
        ));
    }
    let mailer = tb.build();
    mailer
        .send(&email)
        .map(|_| ())
        .map_err(|e| format!("SMTP error: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quota_levels() {
        let q = quota_bytes(1.0);
        assert_eq!(q, 1024 * 1024 * 1024);
        assert_eq!(quota_bytes(0.0), 0);
        assert_eq!(quota_bytes(-3.0), 0);
        assert_eq!(level_for(0, 0, 80), 0);
        assert_eq!(level_for(q / 2, q, 80), 0);
        assert_eq!(level_for((q as f64 * 0.8).ceil() as u64, q, 80), 1);
        assert_eq!(level_for(q - 1, q, 80), 1);
        assert_eq!(level_for(q, q, 80), 2);
        assert_eq!(level_for(q * 2, q, 80), 2);
    }

    #[test]
    fn gb_formatting() {
        assert_eq!(fmt_gb(1024 * 1024 * 1024), "1.00 GB");
        assert_eq!(fmt_gb(0), "0.00 GB");
    }
}
