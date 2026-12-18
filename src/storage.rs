// src/storage.rs
use crate::state::Period;
use crossbeam_channel::Receiver;
use rusqlite::{params, Connection};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct TrafficRecord {
    pub timestamp: i64,
    pub pid: u32,
    pub process_name: String,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub ssid: String,
}

pub fn run_storage(rx: Receiver<TrafficRecord>) -> anyhow::Result<()> {
    let conn = Connection::open("traffic.db")?;
    // Readers in other threads (UI queries, cleanup VACUUM) can briefly hold
    // locks; wait for them instead of dropping a batch with SQLITE_BUSY.
    let _ = conn.busy_timeout(Duration::from_secs(5));

    // Step 1: WAL / synchronous — best-effort, ignore failures.
    let _ = conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;",
    );

    // Step 2: create table + non-ssid indexes.
    // Do NOT create the ssid index here: an older build may have created
    // this table without the ssid column, and indexing a missing column
    // aborts the whole batch → the storage thread dies and stops writing.
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS traffic (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            timestamp INTEGER NOT NULL,
            pid INTEGER NOT NULL,
            process_name TEXT NOT NULL,
            bytes_in INTEGER NOT NULL DEFAULT 0,
            bytes_out INTEGER NOT NULL DEFAULT 0,
            ssid TEXT NOT NULL DEFAULT 'Unknown'
        );
        CREATE INDEX IF NOT EXISTS idx_traffic_ts  ON traffic(timestamp);
        CREATE INDEX IF NOT EXISTS idx_traffic_pid ON traffic(pid);",
    )?;

    // Step 3: migrate — add the ssid column if this DB predates it.
    let mut has_ssid = false;
    if let Ok(mut stmt) = conn.prepare("PRAGMA table_info(traffic)") {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(1)) {
            for name in rows.flatten() {
                if name.eq_ignore_ascii_case("ssid") {
                    has_ssid = true;
                    break;
                }
            }
        }
    }
    if !has_ssid {
        crate::log("[Storage] Migrating traffic table: adding ssid column");
        conn.execute(
            "ALTER TABLE traffic ADD COLUMN ssid TEXT NOT NULL DEFAULT 'Unknown'",
            [],
        )?;
    }

    // Step 4: now that ssid definitely exists, create its index.
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_traffic_ssid ON traffic(ssid)",
        [],
    )?;
    // Composite index keeps per-network reports (ssid + date range) fast on
    // multi-million row databases.
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_traffic_ssid_ts ON traffic(ssid, timestamp)",
        [],
    )?;

    crate::log("[Storage] traffic.db ready");

    // ---- main loop ----
    let mut batch: Vec<TrafficRecord> = Vec::with_capacity(200);
    let mut last_flush = std::time::Instant::now();

    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(r) => batch.push(r),
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {
                flush_batch(&conn, &mut batch)?;
                break;
            }
        }
        if batch.len() >= 200 || last_flush.elapsed() >= Duration::from_secs(2) {
            flush_batch(&conn, &mut batch)?;
            last_flush = std::time::Instant::now();
        }
    }
    Ok(())
}

fn flush_batch(conn: &Connection, batch: &mut Vec<TrafficRecord>) -> anyhow::Result<()> {
    if batch.is_empty() {
        return Ok(());
    }
    let tx = conn.unchecked_transaction()?;
    {
        let mut stmt = tx.prepare(
            "INSERT INTO traffic (timestamp, pid, process_name, bytes_in, bytes_out, ssid)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?;
        for r in batch.iter() {
            stmt.execute(params![
                r.timestamp,
                r.pid,
                r.process_name,
                r.bytes_in as i64,
                r.bytes_out as i64,
                r.ssid
            ])?;
        }
    }
    tx.commit()?;
    batch.clear();
    Ok(())
}

pub fn query_total(conn: &Connection, period: Period) -> anyhow::Result<(u64, u64)> {
    let sql = format!(
        "SELECT COALESCE(SUM(bytes_in),0), COALESCE(SUM(bytes_out),0) FROM traffic WHERE {}",
        period.sql_where()
    );
    conn.query_row(&sql, [], |row| {
        Ok((row.get::<_, i64>(0)? as u64, row.get::<_, i64>(1)? as u64))
    })
    .map_err(Into::into)
}

pub fn query_per_process_name(
    conn: &Connection,
    period: Period,
) -> anyhow::Result<Vec<(String, u64, u64)>> {
    let sql = format!(
        "SELECT process_name, COALESCE(SUM(bytes_in),0), COALESCE(SUM(bytes_out),0)
         FROM traffic
         WHERE process_name NOT LIKE 'PID:%' AND {}
         GROUP BY process_name",
        period.sql_where()
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)? as u64,
            row.get::<_, i64>(2)? as u64,
        ))
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn query_total_for_name(
    conn: &Connection,
    name: &str,
    period: Period,
) -> anyhow::Result<(u64, u64)> {
    let sql = format!(
        "SELECT COALESCE(SUM(bytes_in),0), COALESCE(SUM(bytes_out),0)
         FROM traffic WHERE process_name = ?1 COLLATE NOCASE AND {}",
        period.sql_where()
    );
    conn.query_row(&sql, [name], |row| {
        Ok((row.get::<_, i64>(0)? as u64, row.get::<_, i64>(1)? as u64))
    })
    .map_err(Into::into)
}

pub fn query_hourly_today_by_name(
    conn: &Connection,
    name: &str,
) -> anyhow::Result<Vec<(u32, u64, u64)>> {
    let mut stmt = conn.prepare(
        "SELECT CAST(strftime('%H', timestamp, 'unixepoch', 'localtime') AS INTEGER) AS hr,
                COALESCE(SUM(bytes_in),0), COALESCE(SUM(bytes_out),0)
         FROM traffic
         WHERE process_name = ?1 COLLATE NOCASE
           AND timestamp >= strftime('%s','now','localtime','start of day','utc')
         GROUP BY hr
         ORDER BY hr",
    )?;
    let rows = stmt.query_map([name], |row| {
        Ok((
            row.get::<_, i64>(0)? as u32,
            row.get::<_, i64>(1)? as u64,
            row.get::<_, i64>(2)? as u64,
        ))
    })?;
    Ok(rows.filter_map(|r| r.ok()).collect())
}

pub fn query_total_for_pid(
    conn: &Connection,
    pid: u32,
    period: Period,
) -> anyhow::Result<(u64, u64)> {
    let sql = format!(
        "SELECT COALESCE(SUM(bytes_in),0), COALESCE(SUM(bytes_out),0)
         FROM traffic WHERE pid = ?1 AND {}",
        period.sql_where()
    );
    conn.query_row(&sql, [pid], |row| {
        Ok((row.get::<_, i64>(0)? as u64, row.get::<_, i64>(1)? as u64))
    })
    .map_err(Into::into)
}

pub fn query_hourly_today(conn: &Connection, pid: u32) -> anyhow::Result<Vec<(u32, u64, u64)>> {
    let mut stmt = conn.prepare(
        "SELECT CAST(strftime('%H', timestamp, 'unixepoch', 'localtime') AS INTEGER) AS hr,
                COALESCE(SUM(bytes_in),0), COALESCE(SUM(bytes_out),0)
         FROM traffic
         WHERE pid = ?1
           AND timestamp >= strftime('%s','now','localtime','start of day','utc')
         GROUP BY hr
         ORDER BY hr",
    )?;
    let rows = stmt.query_map([pid], |row| {
        Ok((
            row.get::<_, i64>(0)? as u32,
            row.get::<_, i64>(1)? as u64,
            row.get::<_, i64>(2)? as u64,
        ))
    })?;
    Ok(rows.filter_map(|r| r.ok()).collect())
}

pub struct GraphSeries {
    /// "5s" | "30s" | "hour" | "day" | "month"
    pub granularity: &'static str,
    /// [bucket start (unix seconds), total bytes_in, total bytes_out]
    pub points: Vec<[f64; 3]>,
}

fn graph_bucket_expr(granularity: &str) -> &'static str {
    match granularity {
        "hour" => "CAST(strftime('%s', strftime('%Y-%m-%d %H:00:00', timestamp, 'unixepoch', 'localtime'), 'utc') AS INTEGER)",
        "day" => "CAST(strftime('%s', date(timestamp, 'unixepoch', 'localtime'), 'utc') AS INTEGER)",
        "month" => "CAST(strftime('%s', strftime('%Y-%m-%d 00:00:00', timestamp, 'unixepoch', 'localtime', 'start of month'), 'utc') AS INTEGER)",
        _ => "timestamp",
    }
}

fn sum_graph_buckets(conn: &Connection, expr: &str, where_sql: &str) -> anyhow::Result<Vec<[f64; 3]>> {
    let sql = format!(
        "SELECT {expr} AS bucket_ts,
                COALESCE(SUM(bytes_in), 0), COALESCE(SUM(bytes_out), 0)
         FROM traffic {where_sql}
         GROUP BY bucket_ts ORDER BY bucket_ts ASC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], |row| {
        Ok([
            row.get::<_, i64>(0)? as f64,
            row.get::<_, i64>(1)? as f64,
            row.get::<_, i64>(2)? as f64,
        ])
    })?;
    Ok(rows.filter_map(|r| r.ok()).collect())
}

/// History series for the Live Traffic chart. Each range gets its own bucket
/// granularity: 30 s for the 3-hour view, local hours for 24 hours (24 slots),
/// local days for 1 week (7 slots) and 1 month (30 slots), and local days or
/// months for the unlimited summary. Values are raw byte totals per bucket;
/// the UI converts sub-minute buckets to rates and formats the rest as
/// per-hour / per-day / per-month usage, zero-filling missing buckets.
pub fn query_graph_history(conn: &Connection, hours: f64) -> anyhow::Result<GraphSeries> {
    if hours <= 0.0 {
        let bounds: Option<(Option<f64>, Option<f64>, Option<i64>)> = conn
            .query_row(
                "SELECT CAST(strftime('%s', date(MIN(timestamp), 'unixepoch', 'localtime'), 'utc') AS INTEGER),
                        CAST(strftime('%s', date(MAX(timestamp), 'unixepoch', 'localtime'), 'utc') AS INTEGER),
                        MIN(timestamp)
                 FROM traffic",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .ok();
        let Some((Some(first_day), Some(last_day), Some(_))) = bounds else {
            return Ok(GraphSeries { granularity: "day", points: vec![] });
        };
        let granularity = if last_day - first_day <= 62.0 * 86400.0 { "day" } else { "month" };
        let points = sum_graph_buckets(conn, graph_bucket_expr(granularity), "")?;
        return Ok(GraphSeries { granularity, points });
    }
    if hours <= 3.5 {
        let secs: i64 = if hours <= 0.2 { 5 } else { 30 };
        let expr = format!("(timestamp / {secs}) * {secs}");
        let since = (hours * 3600.0) as i64 + secs;
        let points = sum_graph_buckets(
            conn,
            &expr,
            &format!("WHERE timestamp >= strftime('%s','now') - {since}"),
        )?;
        return Ok(GraphSeries {
            granularity: if secs == 5 { "5s" } else { "30s" },
            points,
        });
    }
    if hours <= 48.0 {
        // 24 hours: one bucket per local hour, current (partial) hour included.
        let where_sql = "WHERE timestamp >= (CAST(strftime('%s', 'now', 'localtime', 'start of day', 'utc') AS INTEGER) \
                         + CAST(strftime('%H', 'now', 'localtime') AS INTEGER) * 3600) - 23 * 3600";
        let points = sum_graph_buckets(conn, graph_bucket_expr("hour"), where_sql)?;
        return Ok(GraphSeries { granularity: "hour", points });
    }
    // 1 week -> 7 daily buckets, 1 month -> 30 daily buckets (today included).
    let days: i64 = if hours <= 168.0 { 7 } else { 30 };
    let where_sql = format!(
        "WHERE timestamp >= CAST(strftime('%s', date('now', 'localtime', '-{} days'), 'utc') AS INTEGER)",
        days - 1
    );
    let points = sum_graph_buckets(conn, graph_bucket_expr("day"), &where_sql)?;
    Ok(GraphSeries { granularity: "day", points })
}

/// Delete traffic rows older than `keep_days` (0 = wipe everything) and
/// reclaim disk space.
pub fn purge_old_history(conn: &Connection, keep_days: u32) -> anyhow::Result<u64> {
    let deleted = if keep_days == 0 {
        conn.execute("DELETE FROM traffic", [])?
    } else {
        let secs = (keep_days as i64) * 86400;
        conn.execute(
            "DELETE FROM traffic WHERE timestamp < strftime('%s','now') - ?1",
            [secs],
        )?
    };
    let _ = conn.execute_batch("VACUUM;");
    Ok(deleted as u64)
}

/// Epoch-second range `[start, end)` covering one local calendar date
/// (`YYYY-MM-DD`). Range predicates on `timestamp` let SQLite use
/// `idx_traffic_ts` instead of scanning every row with strftime().
pub fn day_epoch_range(conn: &Connection, date: &str) -> Option<(i64, i64)> {
    conn.query_row(
        "SELECT CAST(strftime('%s', ?1 || ' 00:00:00', 'utc') AS INTEGER),
                CAST(strftime('%s', date(?1, '+1 day') || ' 00:00:00', 'utc') AS INTEGER)",
        [date],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
    )
    .ok()
}

/// Hourly traffic of one app on one local calendar day. When `ssid` is set
/// only rows recorded on that network are counted.
pub fn query_process_daily_graph(
    conn: &Connection,
    process_name: &str,
    date: &str,
    ssid: Option<&str>,
) -> anyhow::Result<Vec<[f64; 3]>> {
    let Some((start, end)) = day_epoch_range(conn, date) else {
        return Ok(vec![]);
    };
    let mut stmt = conn.prepare(
        "SELECT CAST(strftime('%H', timestamp, 'unixepoch', 'localtime') AS INTEGER) AS hr,
                COALESCE(SUM(bytes_in),0), COALESCE(SUM(bytes_out),0)
         FROM traffic
         WHERE process_name = ?1
           AND timestamp >= ?2 AND timestamp < ?3
           AND (?4 IS NULL OR ssid = ?4)
         GROUP BY hr
         ORDER BY hr",
    )?;
    let rows = stmt.query_map(rusqlite::params![process_name, start, end, ssid], |row| {
        Ok([
            row.get::<_, i64>(0)? as f64,
            row.get::<_, i64>(1)? as f64,
            row.get::<_, i64>(2)? as f64,
        ])
    })?;
    Ok(rows.filter_map(|r| r.ok()).collect())
}

/* ---------- SSID / Network Profile Queries ---------- */

// Placeholder SSIDs written by older builds or while no network was active;
// they are not real Wi-Fi/network names and are hidden from every report.
const SSID_VALID_WHERE: &str = "ssid IS NOT NULL AND ssid != '' AND ssid != 'Unknown' \
     AND ssid NOT LIKE 'Initializing%' AND ssid != 'Offline / Disconnected'";

#[derive(Debug, Clone, PartialEq)]
pub struct SsidProfileRow {
    pub ssid: String,
    pub all_in: u64,
    pub all_out: u64,
    pub today_in: u64,
    pub today_out: u64,
    pub first_seen: i64,
    pub last_seen: i64,
    pub days_active: u32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SsidSummaryRow {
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

#[derive(Debug, Clone, PartialEq)]
pub struct SsidDayRow {
    pub date: String,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub first_ts: i64,
    pub last_ts: i64,
}

/// One row per network profile, ordered by all-time traffic (largest first).
pub fn query_ssid_profiles(conn: &Connection) -> anyhow::Result<Vec<SsidProfileRow>> {
    let sql = format!(
        "SELECT ssid,
                COALESCE(SUM(bytes_in),0), COALESCE(SUM(bytes_out),0),
                COALESCE(SUM(CASE WHEN timestamp >= strftime('%s','now','localtime','start of day','utc') THEN bytes_in  ELSE 0 END),0),
                COALESCE(SUM(CASE WHEN timestamp >= strftime('%s','now','localtime','start of day','utc') THEN bytes_out ELSE 0 END),0),
                MIN(timestamp), MAX(timestamp),
                COUNT(DISTINCT strftime('%Y-%m-%d', timestamp, 'unixepoch', 'localtime'))
         FROM traffic
         WHERE {SSID_VALID_WHERE}
         GROUP BY ssid
         ORDER BY (SUM(bytes_in) + SUM(bytes_out)) DESC, ssid ASC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], |row| {
        Ok(SsidProfileRow {
            ssid: row.get::<_, String>(0)?,
            all_in: row.get::<_, i64>(1)? as u64,
            all_out: row.get::<_, i64>(2)? as u64,
            today_in: row.get::<_, i64>(3)? as u64,
            today_out: row.get::<_, i64>(4)? as u64,
            first_seen: row.get::<_, i64>(5)?,
            last_seen: row.get::<_, i64>(6)?,
            days_active: row.get::<_, i64>(7)? as u32,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Period totals + lifetime span for a single network profile.
pub fn query_ssid_summary(
    conn: &Connection,
    ssid: &str,
) -> anyhow::Result<Option<SsidSummaryRow>> {
    use rusqlite::OptionalExtension;
    let sql = "SELECT
        COALESCE(SUM(CASE WHEN timestamp >= strftime('%s','now','localtime','start of day','utc') THEN bytes_in  ELSE 0 END),0),
        COALESCE(SUM(CASE WHEN timestamp >= strftime('%s','now','localtime','start of day','utc') THEN bytes_out ELSE 0 END),0),
        COALESCE(SUM(CASE WHEN timestamp >= strftime('%s','now','-7 days')    THEN bytes_in  ELSE 0 END),0),
        COALESCE(SUM(CASE WHEN timestamp >= strftime('%s','now','-7 days')    THEN bytes_out ELSE 0 END),0),
        COALESCE(SUM(CASE WHEN timestamp >= strftime('%s','now','localtime','start of month','utc') THEN bytes_in  ELSE 0 END),0),
        COALESCE(SUM(CASE WHEN timestamp >= strftime('%s','now','localtime','start of month','utc') THEN bytes_out ELSE 0 END),0),
        COALESCE(SUM(CASE WHEN timestamp >= strftime('%s','now','localtime','start of year','utc')  THEN bytes_in  ELSE 0 END),0),
        COALESCE(SUM(CASE WHEN timestamp >= strftime('%s','now','localtime','start of year','utc')  THEN bytes_out ELSE 0 END),0),
        COALESCE(SUM(bytes_in),0),
        COALESCE(SUM(bytes_out),0),
        COALESCE(MIN(timestamp),0), COALESCE(MAX(timestamp),0),
        COUNT(DISTINCT strftime('%Y-%m-%d', timestamp, 'unixepoch', 'localtime'))
        FROM traffic WHERE ssid = ?1 HAVING COUNT(*) > 0";
    let row = conn
        .query_row(sql, [ssid], |row| {
            Ok(SsidSummaryRow {
                today_in: row.get::<_, i64>(0)? as u64,
                today_out: row.get::<_, i64>(1)? as u64,
                week_in: row.get::<_, i64>(2)? as u64,
                week_out: row.get::<_, i64>(3)? as u64,
                month_in: row.get::<_, i64>(4)? as u64,
                month_out: row.get::<_, i64>(5)? as u64,
                year_in: row.get::<_, i64>(6)? as u64,
                year_out: row.get::<_, i64>(7)? as u64,
                all_in: row.get::<_, i64>(8)? as u64,
                all_out: row.get::<_, i64>(9)? as u64,
                first_seen: row.get::<_, i64>(10)?,
                last_seen: row.get::<_, i64>(11)?,
                days_active: row.get::<_, i64>(12)? as u32,
            })
        })
        .optional()?;
    Ok(row)
}

/// Day-by-day traffic on one network (local calendar dates, oldest first).
pub fn query_ssid_daily(conn: &Connection, ssid: &str) -> anyhow::Result<Vec<SsidDayRow>> {
    let mut stmt = conn.prepare(
        "SELECT strftime('%Y-%m-%d', timestamp, 'unixepoch', 'localtime') AS day,
                COALESCE(SUM(bytes_in),0), COALESCE(SUM(bytes_out),0),
                MIN(timestamp), MAX(timestamp)
         FROM traffic
         WHERE ssid = ?1
         GROUP BY day
         ORDER BY day ASC",
    )?;
    let rows = stmt.query_map([ssid], |row| {
        Ok(SsidDayRow {
            date: row.get::<_, String>(0)?,
            bytes_in: row.get::<_, i64>(1)? as u64,
            bytes_out: row.get::<_, i64>(2)? as u64,
            first_ts: row.get::<_, i64>(3)?,
            last_ts: row.get::<_, i64>(4)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Per-application traffic on one network. `since` (epoch seconds) limits the
/// window to recent data; `None` means all time.
pub fn query_ssid_processes(
    conn: &Connection,
    ssid: &str,
    since: Option<i64>,
) -> anyhow::Result<Vec<(String, u64, u64)>> {
    let mut stmt = conn.prepare(
        "SELECT process_name, COALESCE(SUM(bytes_in),0), COALESCE(SUM(bytes_out),0)
         FROM traffic
         WHERE ssid = ?1 AND process_name NOT LIKE 'PID:%'
           AND (?2 IS NULL OR timestamp >= ?2)
         GROUP BY process_name
         ORDER BY (SUM(bytes_in) + SUM(bytes_out)) DESC",
    )?;
    let rows = stmt.query_map(rusqlite::params![ssid, since], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)? as u64,
            row.get::<_, i64>(2)? as u64,
        ))
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Networks the PC was connected to on one local calendar day, with totals
/// and the first/last moment of traffic: `(ssid, bytes_in, bytes_out,
/// first_ts, last_ts)`, busiest first.
pub fn query_ssids_for_day(
    conn: &Connection,
    date: &str,
) -> anyhow::Result<Vec<(String, u64, u64, i64, i64)>> {
    let Some((start, end)) = day_epoch_range(conn, date) else {
        return Ok(vec![]);
    };
    let sql = format!(
        "SELECT ssid,
                COALESCE(SUM(bytes_in),0), COALESCE(SUM(bytes_out),0),
                MIN(timestamp), MAX(timestamp)
         FROM traffic
         WHERE timestamp >= ?1 AND timestamp < ?2 AND {SSID_VALID_WHERE}
         GROUP BY ssid
         ORDER BY (SUM(bytes_in) + SUM(bytes_out)) DESC, ssid ASC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([start, end], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)? as u64,
            row.get::<_, i64>(2)? as u64,
            row.get::<_, i64>(3)?,
            row.get::<_, i64>(4)?,
        ))
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Per-application traffic on one network during one local calendar day.
pub fn query_ssid_processes_for_day(
    conn: &Connection,
    ssid: &str,
    date: &str,
) -> anyhow::Result<Vec<(String, u64, u64)>> {
    let Some((start, end)) = day_epoch_range(conn, date) else {
        return Ok(vec![]);
    };
    let mut stmt = conn.prepare(
        "SELECT process_name, COALESCE(SUM(bytes_in),0), COALESCE(SUM(bytes_out),0)
         FROM traffic
         WHERE ssid = ?1 AND timestamp >= ?2 AND timestamp < ?3
           AND process_name NOT LIKE 'PID:%'
         GROUP BY process_name
         ORDER BY (SUM(bytes_in) + SUM(bytes_out)) DESC",
    )?;
    let rows = stmt.query_map(rusqlite::params![ssid, start, end], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)? as u64,
            row.get::<_, i64>(2)? as u64,
        ))
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE traffic (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                timestamp INTEGER NOT NULL,
                pid INTEGER NOT NULL,
                process_name TEXT NOT NULL,
                bytes_in INTEGER NOT NULL DEFAULT 0,
                bytes_out INTEGER NOT NULL DEFAULT 0,
                ssid TEXT NOT NULL DEFAULT 'Unknown'
            );",
        )
        .unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let old = now - 40 * 86400;
        let rows = [
            (now, 10, "chrome.exe", 100, 200),
            (now, 99, "chrome.exe", 50, 0),
            (now, 5, "PID:5", 7, 7),
            (old, 11, "chrome.exe", 1000, 1000),
            (old, 12, "legacy.exe", 3, 4),
        ];
        for (ts, pid, name, bi, bo) in rows {
            conn.execute(
                "INSERT INTO traffic (timestamp, pid, process_name, bytes_in, bytes_out)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![ts, pid, name, bi, bo],
            )
            .unwrap();
        }
        conn
    }

    #[test]
    fn per_name_period_merges_pids_and_skips_unresolved() {
        let conn = memory_db();
        let rows = query_per_process_name(&conn, Period::Today).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0, "chrome.exe");
        assert_eq!((rows[0].1, rows[0].2), (150, 200));

        let all = query_per_process_name(&conn, Period::All).unwrap();
        let mut names: Vec<_> = all.iter().map(|(n, _, _)| n.as_str()).collect();
        names.sort();
        assert_eq!(names, vec!["chrome.exe", "legacy.exe"]);
    }

    #[test]
    fn totals_for_name_ignore_case_and_cross_pid() {
        let conn = memory_db();
        assert_eq!(
            query_total_for_name(&conn, "CHROME.EXE", Period::Today).unwrap(),
            (150, 200)
        );
        assert_eq!(
            query_total_for_name(&conn, "chrome.exe", Period::All).unwrap(),
            (1150, 1200)
        );
        let hourly = query_hourly_today_by_name(&conn, "chrome.exe").unwrap();
        let sum_in: u64 = hourly.iter().map(|(_, bi, _)| *bi).sum();
        assert_eq!(sum_in, 150);
    }

    fn ssid_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE traffic (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                timestamp INTEGER NOT NULL,
                pid INTEGER NOT NULL,
                process_name TEXT NOT NULL,
                bytes_in INTEGER NOT NULL DEFAULT 0,
                bytes_out INTEGER NOT NULL DEFAULT 0,
                ssid TEXT NOT NULL DEFAULT 'Unknown'
            );",
        )
        .unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let old = now - 40 * 86400;
        let rows = [
            ("Home WiFi", now, 10, "chrome.exe", 100, 50),
            ("Home WiFi", now, 10, "chrome.exe", 10, 5),
            ("Home WiFi", now, 5, "PID:5", 7, 7),
            ("Home WiFi", old, 11, "legacy.exe", 4000, 400),
            ("Cafe 5G", now, 12, "spotify.exe", 7, 70),
            ("Unknown", now, 10, "chrome.exe", 1, 1),
            ("Initializing…", now, 10, "chrome.exe", 2, 2),
            ("Offline / Disconnected", now, 10, "chrome.exe", 3, 3),
        ];
        for (ssid, ts, pid, name, bi, bo) in rows {
            conn.execute(
                "INSERT INTO traffic (timestamp, pid, process_name, bytes_in, bytes_out, ssid)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![ts, pid, name, bi, bo, ssid],
            )
            .unwrap();
        }
        conn
    }

    #[test]
    fn ssid_profiles_exclude_placeholders_and_sort_by_usage() {
        let conn = ssid_db();
        let profiles = query_ssid_profiles(&conn).unwrap();
        let names: Vec<&str> = profiles.iter().map(|p| p.ssid.as_str()).collect();
        assert_eq!(names, vec!["Home WiFi", "Cafe 5G"]);
        let home = &profiles[0];
        assert_eq!(home.all_in, 4117);
        assert_eq!(home.all_out, 462);
        assert_eq!(home.today_in, 117);
        assert_eq!(home.today_out, 62);
        assert_eq!(home.days_active, 2);
        assert!(home.first_seen < home.last_seen);
        assert_eq!(profiles[1].all_in, 7);
        assert_eq!(profiles[1].all_out, 70);
    }

    #[test]
    fn ssid_summary_daily_and_process_windows() {
        let conn = ssid_db();
        let s = query_ssid_summary(&conn, "Home WiFi").unwrap().unwrap();
        assert_eq!((s.all_in, s.all_out), (4117, 462));
        assert_eq!((s.today_in, s.today_out), (117, 62));
        assert_eq!(s.days_active, 2);

        let daily = query_ssid_daily(&conn, "Home WiFi").unwrap();
        assert_eq!(daily.len(), 2);
        assert_eq!(daily[0].bytes_in, 4000);
        assert_eq!(daily[1].bytes_in, 117);
        assert_eq!(daily[1].bytes_out, 62);
        assert!(daily[1].first_ts <= daily[1].last_ts);

        let all = query_ssid_processes(&conn, "Home WiFi", None).unwrap();
        let names: Vec<&str> = all.iter().map(|(n, _, _)| n.as_str()).collect();
        assert_eq!(names, vec!["legacy.exe", "chrome.exe"]);
        assert_eq!((all[1].1, all[1].2), (110, 55));

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let recent = query_ssid_processes(&conn, "Home WiFi", Some(now - 7200)).unwrap();
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].0, "chrome.exe");
        assert_eq!((recent[0].1, recent[0].2), (110, 55));

        assert!(query_ssid_summary(&conn, "No Such").unwrap().is_none());
    }

    #[test]
    fn day_report_queries_group_by_network_and_app() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE traffic (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                timestamp INTEGER NOT NULL,
                pid INTEGER NOT NULL,
                process_name TEXT NOT NULL,
                bytes_in INTEGER NOT NULL DEFAULT 0,
                bytes_out INTEGER NOT NULL DEFAULT 0,
                ssid TEXT NOT NULL DEFAULT 'Unknown'
            );",
        )
        .unwrap();
        let local_epoch = |dt: &str| -> i64 {
            conn.query_row(
                "SELECT CAST(strftime('%s', ?1, 'utc') AS INTEGER)",
                [dt],
                |r| r.get(0),
            )
            .unwrap()
        };
        let t1 = local_epoch("2024-05-10 09:15:00");
        let t2 = local_epoch("2024-05-10 22:40:00");
        let t3 = local_epoch("2024-05-11 00:10:00");
        let rows = [
            ("Home WiFi", t1, "chrome.exe", 100, 20),
            ("Home WiFi", t2, "spotify.exe", 5, 55),
            ("Home WiFi", t2, "chrome.exe", 10, 0),
            ("Cafe 5G", t1, "chrome.exe", 7, 3),
            ("Home WiFi", t3, "chrome.exe", 999, 999),
            ("Unknown", t2, "chrome.exe", 1, 1),
        ];
        for (ssid, ts, name, bi, bo) in rows {
            conn.execute(
                "INSERT INTO traffic (timestamp, pid, process_name, bytes_in, bytes_out, ssid)
                 VALUES (?1, 1, ?2, ?3, ?4, ?5)",
                params![ts, name, bi, bo, ssid],
            )
            .unwrap();
        }

        let ssids = query_ssids_for_day(&conn, "2024-05-10").unwrap();
        assert_eq!(
            ssids,
            vec![
                ("Home WiFi".to_string(), 115, 75, t1, t2),
                ("Cafe 5G".to_string(), 7, 3, t1, t1),
            ]
        );
        assert!(query_ssids_for_day(&conn, "2024-05-12").unwrap().is_empty());

        let apps = query_ssid_processes_for_day(&conn, "Home WiFi", "2024-05-10").unwrap();
        assert_eq!(
            apps,
            vec![
                ("chrome.exe".to_string(), 110, 20),
                ("spotify.exe".to_string(), 5, 55),
            ]
        );

        let graph_all = query_process_daily_graph(&conn, "chrome.exe", "2024-05-10", None).unwrap();
        assert_eq!(graph_all.len(), 2);
        assert_eq!(graph_all[0], [9.0, 107.0, 23.0]);
        assert_eq!(graph_all[1], [22.0, 11.0, 1.0]);
        let graph_home =
            query_process_daily_graph(&conn, "chrome.exe", "2024-05-10", Some("Home WiFi")).unwrap();
        assert_eq!(graph_home[0], [9.0, 100.0, 20.0]);
        assert_eq!(graph_home[1], [22.0, 10.0, 0.0]);
    }
}
