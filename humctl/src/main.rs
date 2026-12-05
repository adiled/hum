use std::process::{Command, ExitCode};

use anyhow::{Context, Result, anyhow, bail};
use service_manager::{
    ServiceLabel, ServiceLevel, ServiceManager, ServiceStartCtx, ServiceStopCtx,
};

const USAGE: &str = "\
humctl — operate the humd daemon.

Usage:
  humctl start
  humctl stop
  humctl restart
  humctl status
  humctl logs   [-n LINES]
  humctl health
  humctl thehum
  humctl revoke    <hid>...
  humctl unrevoke  <hid>...
  humctl revocations

A revoked hid is refused the socket at hello. The list is read when humd
starts, so restart after revoking.
";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("humctl: {e:#}");
            ExitCode::from(1)
        }
    }
}

fn run() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let verb = args.next().ok_or_else(|| anyhow!("{USAGE}"))?;
    if matches!(verb.as_str(), "--help" | "-h" | "help") {
        print!("{USAGE}");
        return Ok(());
    }
    match verb.as_str() {
        "start" => start(),
        "stop" => stop(),
        "restart" => {
            let _ = stop();
            start()
        }
        "status" => status(),
        "logs" => logs(parse_lines(args.collect::<Vec<_>>())),
        "health" => health(),
        "thehum" => thehum(),
        "revoke" => revoke(args.collect::<Vec<_>>()),
        "unrevoke" => unrevoke(args.collect::<Vec<_>>()),
        "revocations" => revocations(),
        other => bail!("unknown verb '{other}'\n{USAGE}"),
    }
}

fn parse_lines(rest: Vec<String>) -> u32 {
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        if matches!(a.as_str(), "-n" | "--lines")
            && let Some(v) = it.next()
            && let Ok(n) = v.parse()
        {
            return n;
        }
    }
    200
}

fn label() -> ServiceLabel {
    ServiceLabel {
        qualifier: None,
        organization: None,
        application: "humd".to_string(),
    }
}

fn manager() -> Result<Box<dyn ServiceManager>> {
    let mut mgr =
        <dyn ServiceManager>::native().context("no native service manager available on this OS")?;
    mgr.set_level(ServiceLevel::User)
        .context("service manager does not support user-level services on this OS")?;
    Ok(mgr)
}

fn start() -> Result<()> {
    manager()?
        .start(ServiceStartCtx { label: label() })
        .context("start humd")
}
fn stop() -> Result<()> {
    manager()?
        .stop(ServiceStopCtx { label: label() })
        .context("stop humd")
}

fn status() -> Result<()> {
    #[cfg(target_os = "linux")]
    let s = Command::new("systemctl")
        .args(["--user", "status", "--no-pager", "humd"])
        .status()?;
    #[cfg(target_os = "macos")]
    let s = {
        let uid = unsafe { geteuid() };
        Command::new("launchctl")
            .args(["print", &format!("gui/{uid}/humd")])
            .status()?
    };
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let s = bail!("status is only implemented for linux + macos");
    if !s.success() {
        std::process::exit(s.code().unwrap_or(1));
    }
    Ok(())
}

fn logs(lines: u32) -> Result<()> {
    match hum_paths::daemon_logs("humd") {
        hum_paths::DaemonLogs::Journald { unit } => {
            Command::new("journalctl")
                .args([
                    "--user",
                    "-u",
                    &unit,
                    "--no-pager",
                    "-n",
                    &lines.to_string(),
                ])
                .status()
                .context("journalctl")?;
        }
        hum_paths::DaemonLogs::Files { stdout, stderr } => {
            Command::new("tail")
                .args(["-n", &lines.to_string()])
                .arg(stdout)
                .arg(stderr)
                .status()
                .context("tail")?;
        }
    }
    Ok(())
}

fn health() -> Result<()> {
    let sock = hum_paths::thrum_sock_resolved();
    use std::io::Read;
    use std::os::unix::net::UnixStream;
    use std::time::Duration;
    if !sock.exists() {
        bail!("socket file missing: {}", sock.display());
    }
    let mut s =
        UnixStream::connect(&sock).with_context(|| format!("connect {}", sock.display()))?;
    s.set_read_timeout(Some(Duration::from_secs(1)))?;
    let mut buf = [0u8; 256];
    match s.read(&mut buf) {
        Ok(0) => bail!("socket closed without breath"),
        Ok(_) => {
            println!("humd: ✓ live at {}", sock.display());
            Ok(())
        }
        Err(e) => bail!("no breath within 1s: {e}"),
    }
}

fn thehum() -> Result<()> {
    let dir = hum_paths::thehum_dir();
    println!("thehum dir:    {}", dir.display());
    let days = if dir.exists() { thehum::read::day_files(&dir)? } else { Vec::new() };
    let total_bytes: u64 = days
        .iter()
        .filter_map(|d| std::fs::metadata(d).ok())
        .map(|m| m.len())
        .sum();
    let latest = days
        .last()
        .and_then(|d| d.file_stem())
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "(none)".to_string());
    let held = if dir.exists() { thehum::read::read_all_held(&dir)? } else { thehum::read::Held::default() };

    println!("day files:     {}", days.len());
    println!("latest day:    {latest}");
    println!("events held:   {}", held.events.len());
    println!("unreadable:    {}", held.unreadable.len());
    let mut chains: std::collections::BTreeMap<&str, (u64, u64)> = std::collections::BTreeMap::new();
    for e in &held.events {
        let (first, last) = chains.entry(e.author.as_str()).or_insert((e.seq, e.seq));
        *first = (*first).min(e.seq);
        *last = (*last).max(e.seq);
    }
    for (author, (first, last)) in &chains {
        println!("chain:         {author} seq {first}..{last}");
    }
    println!("total bytes:   {total_bytes}");
    Ok(())
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn geteuid() -> u32;
}

fn revoke(hids: Vec<String>) -> Result<()> {
    if hids.is_empty() {
        bail!("revoke needs at least one hid\n{USAGE}");
    }
    let mut list = hum_paths::Revocations::read();
    let mut added = 0usize;
    for hid in &hids {
        if list.revoke(hid) {
            println!("revoked {hid}");
            added += 1;
        } else {
            println!("already revoked {hid}");
        }
    }
    list.write().context("write revocation list")?;
    if added > 0 {
        println!("restart humd for this to take effect");
    }
    Ok(())
}

fn unrevoke(hids: Vec<String>) -> Result<()> {
    if hids.is_empty() {
        bail!("unrevoke needs at least one hid\n{USAGE}");
    }
    let mut list = hum_paths::Revocations::read();
    let mut removed = 0usize;
    for hid in &hids {
        if list.unrevoke(hid) {
            println!("unrevoked {hid}");
            removed += 1;
        } else {
            println!("not revoked {hid}");
        }
    }
    list.write().context("write revocation list")?;
    if removed > 0 {
        println!("restart humd for this to take effect");
    }
    Ok(())
}

fn revocations() -> Result<()> {
    let list = hum_paths::Revocations::read();
    if list.revoked.is_empty() {
        println!("no revoked bees");
        return Ok(());
    }
    println!("{} revoked:", list.revoked.len());
    for hid in &list.revoked {
        println!("  {hid}");
    }
    Ok(())
}
