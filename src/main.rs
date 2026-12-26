#![forbid(unsafe_code)]
mod config;
mod monitor;
mod policy;
mod probe;
#[cfg(test)]
mod tests;
mod xray;

use config::Config;
use monitor::{Monitor, epoch};
use std::{env, fs, process::ExitCode, time::Instant};

fn publish(file: &str, data: &str) -> Result<(), String> {
    let temp = format!("{file}.{}.tmp", std::process::id());
    let write = || -> std::io::Result<()> {
        use std::io::Write;
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        f.write_all(data.as_bytes())?;
        drop(f);
        fs::rename(&temp, file)
    };
    write().map_err(|_| "status write failed".into())
}
async fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args == ["--version"] {
        println!("v2rayorbit {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let usage = "usage: v2rayorbit check|once|watch CONFIG.json [STATUS.json]";
    if args == ["--help"] {
        println!("{usage}");
        return Ok(());
    }
    if !(2..=3).contains(&args.len()) || !matches!(args[0].as_str(), "check" | "once" | "watch") {
        return Err(usage.into());
    }
    let original = fs::read(&args[1]).map_err(|_| "cannot read config")?;
    let cfg = Config::parse(&original)?;
    let changed = || fs::read(&args[1]).ok().as_ref() != Some(&original);
    let mut monitor = Monitor::new(&cfg)?;
    if args[0] == "check" {
        println!("configuration valid");
        return Ok(());
    }
    if let Some(status) = args.get(2) {
        let path = std::path::Path::new(status);
        if path.exists()
            && (fs::canonicalize(path).ok() == fs::canonicalize(&args[1]).ok()
                || [&cfg.wan_file, &cfg.ca_file]
                    .into_iter()
                    .flatten()
                    .any(|f| fs::canonicalize(f).ok() == fs::canonicalize(path).ok()))
        {
            return Err("status path overlaps an input".into());
        }
    }
    loop {
        let start = Instant::now();
        let initial = epoch(&cfg);
        if changed() {
            return Err("configuration changed, restart required".into());
        }
        let mut report = monitor.cycle(&cfg).await;
        let stale = changed();
        if stale {
            report.reason = policy::Reason::Stale;
            report.proposal = None;
            report.valid_for_s = 0;
        }
        let data = serde_json::to_string(&report).map_err(|_| "status serialization failed")?;
        if let Some(file) = args.get(2) {
            publish(file, &data)?
        } else {
            println!("{data}")
        }
        if stale {
            return Err("configuration changed, restart required".into());
        }
        if args[0] == "once" {
            return Ok(());
        }
        monitor.wait(&cfg, &report, start, initial).await;
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    tokio::select! {
        result=run()=>match result {
            Ok(())=>ExitCode::SUCCESS,
            Err(message)=>{eprintln!("{message}"); ExitCode::FAILURE}
        },
        _=tokio::signal::ctrl_c()=>ExitCode::SUCCESS,
    }
}
