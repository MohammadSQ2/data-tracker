use crate::rules::{Action, Direction, Logic, Protocol, Rule, RulesStore};
use std::os::windows::process::CommandExt;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x08000000;

struct BlockAllCache {
    value: bool,
    last_check: Instant,
}

static BLOCK_ALL_CACHE: OnceLock<Mutex<BlockAllCache>> = OnceLock::new();

fn block_all_cache() -> &'static Mutex<BlockAllCache> {
    BLOCK_ALL_CACHE.get_or_init(|| {
        Mutex::new(BlockAllCache {
            value: false,
            last_check: Instant::now() - Duration::from_secs(3600),
        })
    })
}

pub fn run_ps(script: &str) -> bool {
    std::process::Command::new("powershell")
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
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Reject anything that is not a bare IP or a valid CIDR so a crafted
/// blocklist entry can never inject extra PowerShell commands.
fn is_safe_ip_or_cidr(s: &str) -> bool {
    let s = s.trim();
    if s.is_empty() {
        return false;
    }
    if let Some((ip_part, prefix)) = s.split_once('/') {
        let Ok(ip) = ip_part.parse::<std::net::IpAddr>() else {
            return false;
        };
        let Ok(mask) = prefix.parse::<u8>() else {
            return false;
        };
        match ip {
            std::net::IpAddr::V4(_) => mask <= 32,
            std::net::IpAddr::V6(_) => mask <= 128,
        }
    } else {
        s.parse::<std::net::IpAddr>().is_ok()
    }
}

fn sanitize(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn set_block_all(enable: bool) -> anyhow::Result<()> {
    let script = if enable {
        "$ErrorActionPreference='Stop'; try { New-NetFirewallRule -DisplayName 'GWRS-BLOCK-ALL-ALLOW-DEFENDER-OUT' -Direction Outbound -Service 'WinDefend' -Action Allow -Profile Any -ErrorAction Stop | Out-Null; New-NetFirewallRule -DisplayName 'GWRS-BLOCK-ALL-ALLOW-DEFENDER-IN' -Direction Inbound -Service 'WinDefend' -Action Allow -Profile Any -ErrorAction Stop | Out-Null; New-NetFirewallRule -DisplayName 'GWRS-BLOCK-ALL-OUT' -Direction Outbound -Action Block -Profile Any -ErrorAction Stop | Out-Null; New-NetFirewallRule -DisplayName 'GWRS-BLOCK-ALL-IN' -Direction Inbound -Action Block -Profile Any -ErrorAction Stop | Out-Null } catch { Get-NetFirewallRule -DisplayName 'GWRS-BLOCK-ALL-*' -ErrorAction SilentlyContinue | Remove-NetFirewallRule -ErrorAction SilentlyContinue; throw }"
    } else {
        "$ErrorActionPreference='Stop'; Remove-NetFirewallRule -DisplayName 'GWRS-BLOCK-ALL-*' -EA SilentlyContinue"
    };
    if !run_ps(script) {
        anyhow::bail!("Windows Firewall rejected the Block All update");
    }
    if let Ok(mut c) = block_all_cache().lock() {
        c.value = enable;
        c.last_check = Instant::now();
    }
    Ok(())
}

pub fn get_block_all_status() -> bool {
    {
        let c = block_all_cache().lock().unwrap_or_else(|e| e.into_inner());
        if c.last_check.elapsed() < Duration::from_secs(30) {
            return c.value;
        }
    }
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile","-NonInteractive","-ExecutionPolicy","Bypass","-Command",
            "if ((Get-NetFirewallRule -DisplayName 'GWRS-BLOCK-ALL-OUT' -EA SilentlyContinue) -and (Get-NetFirewallRule -DisplayName 'GWRS-BLOCK-ALL-IN' -EA SilentlyContinue)) { 'YES' } else { 'NO' }"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok();
    let Some(output) = out else {
        return false;
    };
    if !output.status.success() {
        return false;
    }
    let s = String::from_utf8_lossy(&output.stdout);
    let result = s.trim().eq_ignore_ascii_case("YES");
    if let Ok(mut c) = block_all_cache().lock() {
        c.value = result;
        c.last_check = Instant::now();
    }
    result
}

pub fn block_outbound(path: &str) -> anyhow::Result<String> {
    if crate::procinfo::is_glasswire_component(path) {
        anyhow::bail!("Data Tracker cannot block itself");
    }
    if path.trim().is_empty() || !std::path::Path::new(path).is_absolute() {
        anyhow::bail!("program path must be a non-empty absolute path");
    }
    if !std::path::Path::new(path).is_file() {
        anyhow::bail!("program file does not exist: {path}");
    }
    let name = format!("GWRS-APP-OUT-{}", sanitize(path));
    let ps = format!("$ErrorActionPreference='Stop'; Remove-NetFirewallRule -DisplayName '{}' -EA SilentlyContinue; New-NetFirewallRule -DisplayName '{}' -Direction Outbound -Program '{}' -Action Block -Profile Any -Enabled True | Out-Null; Write-Output 'OK'", name, name, path.replace('\'', "''"));
    if !run_ps(&ps) {
        anyhow::bail!("failed to apply outbound firewall rule for {path}");
    }
    Ok(name)
}

pub fn block_inbound(path: &str) -> anyhow::Result<String> {
    if crate::procinfo::is_glasswire_component(path) {
        anyhow::bail!("Data Tracker cannot block itself");
    }
    if path.trim().is_empty() || !std::path::Path::new(path).is_absolute() {
        anyhow::bail!("program path must be a non-empty absolute path");
    }
    if !std::path::Path::new(path).is_file() {
        anyhow::bail!("program file does not exist: {path}");
    }
    let name = format!("GWRS-APP-IN-{}", sanitize(path));
    let ps = format!("$ErrorActionPreference='Stop'; Remove-NetFirewallRule -DisplayName '{}' -EA SilentlyContinue; New-NetFirewallRule -DisplayName '{}' -Direction Inbound -Program '{}' -Action Block -Profile Any -Enabled True | Out-Null; Write-Output 'OK'", name, name, path.replace('\'', "''"));
    if !run_ps(&ps) {
        anyhow::bail!("failed to apply inbound firewall rule for {path}");
    }
    Ok(name)
}

pub fn delete_rule(name: &str) -> anyhow::Result<()> {
    let script = format!(
        "$ErrorActionPreference='Stop'; Remove-NetFirewallRule -DisplayName '{}' -EA SilentlyContinue",
        name.replace('\'', "''")
    );
    if !run_ps(&script) {
        anyhow::bail!("failed to remove firewall rule {name}");
    }
    Ok(())
}

/// Append the New-NetFirewallRule calls for one rule to `buf` instead of
/// shelling out. The whole ruleset is then applied in a single PowerShell
/// invocation, which turns a 10-30x process-spawn storm into one call.
fn build_rule_cmds(rule: &Rule, suffix: &str, prog: Option<&str>, buf: &mut String) {
    let dirs = match rule.direction {
        Direction::In => vec!["Inbound"],
        Direction::Out => vec!["Outbound"],
        Direction::Both => vec!["Inbound", "Outbound"],
    };
    let action = match rule.action {
        Action::Allow => "Allow",
        Action::Block => "Block",
    };
    let proto = match rule.protocol {
        Protocol::Any => None,
        Protocol::Tcp => Some("TCP"),
        Protocol::Udp => Some("UDP"),
    };

    for dir in dirs {
        let name = format!("GWRS-{}-{}-{}", rule.id, suffix, dir.to_lowercase());
        buf.push_str(&format!(
            "New-NetFirewallRule -DisplayName '{}' -Direction {} -Action {} ",
            name, dir, action
        ));
        if let Some(p) = prog {
            buf.push_str(&format!("-Program '{}' ", p.replace('\'', "''")));
        }
        if let Some(svc) = &rule.service_name {
            if !svc.is_empty() {
                buf.push_str(&format!("-Service '{}' ", svc.replace('\'', "''")));
            }
        }
        if let Some(p) = proto {
            buf.push_str(&format!("-Protocol {} ", p));
        }
        if let (Some(s), Some(e)) = (rule.local_port_start, rule.local_port_end) {
            if s == e {
                buf.push_str(&format!("-LocalPort {} ", s));
            } else {
                buf.push_str(&format!("-LocalPort {}-{} ", s, e));
            }
        }
        if let (Some(s), Some(e)) = (rule.remote_port_start, rule.remote_port_end) {
            if s == e {
                buf.push_str(&format!("-RemotePort {} ", s));
            } else {
                buf.push_str(&format!("-RemotePort {}-{} ", s, e));
            }
        }
        if let Some(ip) = &rule.remote_ip {
            if is_safe_ip_or_cidr(ip) {
                buf.push_str(&format!("-RemoteAddress '{}' ", ip.trim()));
            }
        }
        if let Some(ip) = &rule.local_ip {
            if is_safe_ip_or_cidr(ip) {
                buf.push_str(&format!("-LocalAddress '{}' ", ip.trim()));
            }
        }
        if let Some(alias) = &rule.interface_alias {
            if !alias.is_empty() {
                buf.push_str(&format!("-InterfaceAlias '{}' ", alias.replace('\'', "''")));
            }
        }
        buf.push_str("-Profile Any -Enabled True | Out-Null\n");
    }
}

pub fn apply_all(store: &RulesStore) {
    let mut script = String::from(
        "$ErrorActionPreference='SilentlyContinue'\n\
         Get-NetFirewallRule -DisplayName 'GWRS-*' -EA SilentlyContinue \
         | Where-Object { $_.DisplayName -notlike 'GWRS-APP-*' -and $_.DisplayName -notlike 'GWRS-BLOCK-ALL-*' } \
         | Remove-NetFirewallRule -EA SilentlyContinue\n"
    );

    for rule in &store.data.rules {
        if !rule.enabled {
            continue;
        }
        let programs = crate::rules::expand_program_paths(rule.program.as_deref());
        if programs.is_empty() {
            build_rule_cmds(rule, "main", None, &mut script);
        } else if rule.logic == Logic::And {
            for (i, p) in programs.iter().enumerate() {
                build_rule_cmds(rule, &format!("and{}", i), Some(p), &mut script);
            }
        } else {
            for (i, p) in programs.iter().enumerate() {
                build_rule_cmds(rule, &format!("or{}", i), Some(p), &mut script);
            }
            if rule.remote_ip.is_some()
                || rule.remote_port_start.is_some()
                || rule.service_name.is_some()
            {
                build_rule_cmds(rule, "or-net", None, &mut script);
            }
        }
    }

    for (i, ip) in store.data.blocklist_ips.iter().enumerate() {
        if !is_safe_ip_or_cidr(ip) {
            continue;
        }
        let clean_ip = ip.trim();
        let name = format!("GWRS-blocklist-{}", i);
        script.push_str(&format!(
            "New-NetFirewallRule -DisplayName '{}' -Direction Outbound -Action Block -RemoteAddress '{}' -Profile Any | Out-Null\n\
             New-NetFirewallRule -DisplayName '{}-in' -Direction Inbound -Action Block -RemoteAddress '{}' -Profile Any | Out-Null\n",
            name, clean_ip, name, clean_ip
        ));
    }

    if !run_ps(&script) {
        crate::log("[Firewall] failed to apply managed ruleset");
    }
}

pub fn kill_process(pid: u32) -> anyhow::Result<()> {
    if pid == 0 || pid == std::process::id() {
        anyhow::bail!("invalid or protected process ID");
    }
    let out = std::process::Command::new("taskkill")
        .args(["/F", "/PID", &pid.to_string()])
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    if !out.status.success() {
        let error = String::from_utf8_lossy(&out.stderr).trim().to_string();
        anyhow::bail!("taskkill failed for PID {pid}: {error}");
    }
    Ok(())
}
