#![forbid(unsafe_code)]
mod config;
mod monitor;
mod policy;
mod probe;
#[cfg(test)]
mod tests;
mod xray;

use config::{CONFIG_BYTES, Config, read_bounded};
use monitor::{Monitor, epoch};
use std::{env, fs, process::ExitCode, time::Instant};

fn publish(file: &str, data: &str) -> Result<(), String> {
    let temp = format!("{file}.{}.tmp", std::process::id());
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut f = options
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(|_| "status write failed")?;
    let write = || -> std::io::Result<()> {
        use std::io::Write;
        f.write_all(data.as_bytes())?;
        drop(f);
        fs::rename(&temp, file)
    };
    write().map_err(|_| {
        let _ = fs::remove_file(temp);
        "status write failed".into()
    })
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
    let original =
        read_bounded(args[1].as_ref(), CONFIG_BYTES).map_err(|_| "cannot read config")?;
    let cfg = Config::parse(&original)?;
    let changed = || read_bounded(args[1].as_ref(), CONFIG_BYTES).ok().as_ref() != Some(&original);
    let mut monitor = Monitor::new(&cfg)?;
    if args[0] == "check" {
        println!("configuration valid");
        return Ok(());
    }
    if let Some(status) = args.get(2) {
        let path = std::path::Path::new(status);
        if cfg.wan_file.as_deref() == Some(path)
            || path.exists()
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
