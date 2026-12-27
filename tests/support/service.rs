//! Exercise the installed package under the real opkg or apk, procd, netifd and rpcd.
//! Every stage changes the system. Run it only in a guest that will be discarded.
use super::*;
use std::collections::BTreeMap;

const BINARY: &str = "/usr/bin/v2rayorbit";
const INIT: &str = "/etc/init.d/v2rayorbit";
const CONFIG: &str = "/etc/v2rayorbit.json";
const UCI: &str = "/etc/config/v2rayorbit";
const RUNTIME: &str = "/var/run/v2rayorbit";
const STATUS: &str = "/var/run/v2rayorbit/status.json";
const WAN: &str = "/var/run/v2rayorbit/wan";
const EDITED_LIMIT: u32 = 4321;

fn attempt(program: &str, args: &[&str]) -> (bool, String) {
    let out = Command::new(program).args(args).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    (
        out.status.success(),
        text + &String::from_utf8_lossy(&out.stderr),
    )
}

fn sh(program: &str, args: &[&str]) -> String {
    let (ok, text) = attempt(program, args);
    assert!(ok, "{program} {args:?}: {text}");
    text
}

fn eventually<T>(what: &str, seconds: u64, mut check: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(value) = check() {
            return value;
        }
        assert!(
            start.elapsed() < Duration::from_secs(seconds),
            "timed out waiting for {what}, last status {:?}",
            fs::read_to_string(STATUS)
        );
        thread::sleep(Duration::from_millis(50));
    }
}

/// PIDs whose executable is the packaged monitor. A replaced binary ends in " (deleted)".
fn monitors() -> Vec<(u32, String)> {
    fs::read_dir("/proc")
        .unwrap()
        .flatten()
        .filter_map(|entry| {
            let pid = entry.file_name().to_str()?.parse().ok()?;
            let exe = fs::read_link(entry.path().join("exe")).ok()?;
            let exe = exe.to_str()?.to_owned();
            exe.starts_with(BINARY).then_some((pid, exe))
        })
        .collect()
}

fn single() -> u32 {
    eventually("exactly one current monitor", 60, || {
        match monitors().as_slice() {
            [(pid, exe)] if exe == BINARY => Some(*pid),
            _ => None,
        }
    })
}

fn gone() {
    eventually("no monitor", 30, || monitors().is_empty().then_some(()));
    // A delayed procd respawn would appear after its five-second wait.
    thread::sleep(Duration::from_secs(7));
    assert!(monitors().is_empty(), "monitor came back");
}

fn status() -> Option<Value> {
    let raw = fs::read_to_string(STATUS).ok()?;
    for private in [".example.test", "https:", "/etc/", "ca.pem", "node-a"] {
        assert!(!raw.contains(private), "status exposes {private}");
    }
    Some(serde_json::from_str(&raw).expect("status must be replaced atomically"))
}

fn reason(expected: &str) -> Value {
    eventually(expected, 120, || {
        status().filter(|s| s["reason"] == expected)
    })
}

fn ubus_status() -> Value {
    let raw = sh("ubus", &["call", "v2rayorbit", "status"]);
    assert!(raw.len() < 8192, "unbounded status");
    serde_json::from_str(&raw).unwrap()
}

fn uci_enabled(value: &str) {
    sh("uci", &["set", &format!("v2rayorbit.main.enabled={value}")]);
    sh("uci", &["commit", "v2rayorbit"]);
    // reload_config compares with its previous run, so call it after every change.
    sh("reload_config", &[]);
}

/// Files that belong to the administrator or to another package.
fn neighbours() -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    for dir in ["/etc/config", "/etc/xray"] {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            // Package managers keep a replaced default beside an edited file of our own.
            let ours = entry
                .file_name()
                .to_string_lossy()
                .starts_with("v2rayorbit");
            if !ours && entry.path().is_file() {
                files.insert(entry.path(), fs::read(entry.path()).unwrap());
            }
        }
    }
    assert!(files.keys().any(|f| f.ends_with("network")));
    files
}

struct Packages {
    apk: bool,
    old: String,
    new: String,
}

impl Packages {
    fn find() -> Self {
        let dir = env::var("ORBIT_TEST_PACKAGES").expect("ORBIT_TEST_PACKAGES is required");
        let apk = Path::new("/usr/bin/apk").exists();
        let ext = if apk { "apk" } else { "ipk" };
        Self {
            apk,
            old: format!("{dir}/old.{ext}"),
            new: format!("{dir}/new.{ext}"),
        }
    }
    fn install(&self, file: &str) {
        let text = if self.apk {
            sh("apk", &["add", "--allow-untrusted", file])
        } else {
            sh("opkg", &["install", "--force-downgrade", file])
        };
        println!("{}", text.trim());
    }
    fn version(&self) -> String {
        let text = if self.apk {
            sh("apk", &["list", "--installed", "v2rayorbit"])
        } else {
            sh("opkg", &["list-installed", "v2rayorbit"])
        };
        text.trim().to_owned()
    }
    fn remove(&self) {
        let args: &[&str] = if self.apk { &["del"] } else { &["remove"] };
        let program = if self.apk { "apk" } else { "opkg" };
        println!("{}", sh(program, &[args, &["v2rayorbit"]].concat()).trim());
    }
}

pub fn run() {
    assert_eq!(
        env::var("ORBIT_TEST_DISPOSABLE").as_deref(),
        Ok("1"),
        "set ORBIT_TEST_DISPOSABLE=1 only in a guest that will be discarded"
    );
    let stage = env::var("ORBIT_TEST_STAGE").expect("ORBIT_TEST_STAGE is required");
    match stage.as_str() {
        "install" => install(),
        "boot" => boot(),
        "service" => service(),
        "autostart" => autostart(),
        "replace" => replace(),
        "remove" => remove(),
        "measure" => measure(),
        "latency" => latency(),
        other => panic!("unknown stage {other}"),
    }
    println!("STAGE-PASS {stage}");
}

fn install() {
    assert!(!Path::new(BINARY).exists(), "expected a clean guest");
    let before = neighbours();
    let packages = Packages::find();
    packages.install(&packages.old);
    println!("installed {}", packages.version());
    assert!(
        before == neighbours(),
        "installation changed other settings"
    );
    assert!(fs::read_to_string(UCI).unwrap().contains("enabled '0'"));
    for file in [BINARY, INIT, "/usr/libexec/rpcd/v2rayorbit"] {
        assert!(sh("ls", &["-l", file]).starts_with("-rwxr-xr-x"), "{file}");
    }
    sh(BINARY, &["check", CONFIG]);
    // Both package kinds enable the init script. The UCI switch keeps the monitor off.
    assert!(sh("ls", &["/etc/rc.d"]).contains("v2rayorbit"));
    sh(INIT, &["start"]);
    gone();
    assert!(!Path::new(STATUS).exists());
    wait_for_rpcd(20);
    assert_eq!(ubus_status(), json!({"reason":"no_snapshot"}));
    fs::create_dir_all(RUNTIME).unwrap();
    fs::write(STATUS, vec![b'x'; 9000]).unwrap();
    assert_eq!(ubus_status(), json!({"reason":"no_snapshot"}));
    fs::remove_file(STATUS).unwrap();
    fs::remove_dir(RUNTIME).unwrap();
}

fn wait_for_rpcd(seconds: u64) {
    eventually("rpcd discovery", seconds, || {
        let (ok, name) = attempt("ubus", &["list", "v2rayorbit"]);
        (ok && name.trim() == "v2rayorbit").then_some(())
    });
}

fn boot() {
    // rc.d ran the enabled init script. The UCI switch still keeps it off.
    assert!(sh("ls", &["/etc/rc.d"]).contains("v2rayorbit"));
    gone();
    // Slow guests can expose the serial console before rpcd has loaded its plugins.
    wait_for_rpcd(60);
    assert!(
        monitors().is_empty(),
        "disabled monitor started during boot"
    );
    assert_eq!(ubus_status(), json!({"reason":"no_snapshot"}));
}

struct Lab {
    workspace: Workspace,
    ports: [u16; 4],
    a: Responder,
    b: Responder,
    config: Value,
}

fn xray() -> PathBuf {
    env::var_os("XRAY_BIN")
        .unwrap_or_else(|| "/usr/bin/xray".into())
        .into()
}

impl Lab {
    fn new(profile: &str) -> Self {
        let workspace = Workspace::named("service");
        let root = &workspace.0;
        let tls = certificates(root);
        let (a, b) = (Responder::new(tls.clone()), Responder::new(tls));
        let reserved = [(); 4].map(|_| TcpListener::bind((HOST, 0)).unwrap());
        let ports = reserved.each_ref().map(|s| s.local_addr().unwrap().port());
        let (mut config, core) = two_paths(root, ports, &a, &b, "service-lab");
        fs::write(root.join("core.json"), core.to_string()).unwrap();
        config["wan_file"] = json!(WAN);
        config["profile"] = json!(profile);
        config["timeout_ms"] = json!(3000);
        config["request_limit"] = json!(EDITED_LIMIT);
        Self {
            workspace,
            ports,
            a,
            b,
            config,
        }
    }
    fn write(&self) {
        fs::write(CONFIG, self.config.to_string()).unwrap();
    }
}

fn service() {
    let before = neighbours();
    let mut lab = Lab::new("fast");
    let (root, xray) = (lab.workspace.0.clone(), xray());
    let mut core = Core::start(&root, &xray, lab.ports[0], "service-lab");

    uci_enabled("1");
    single();
    eventually("report with the default configuration", 60, status);
    fs::write(CONFIG, "{").unwrap();
    attempt(INIT, &["start"]);
    gone();
    assert!(
        status().is_none(),
        "invalid configuration left a stale status"
    );
    println!("passed invalid configuration");

    lab.write();
    sh("ifdown", &["wan"]);
    eventually("WAN down", 30, || {
        let raw = sh("ubus", &["call", "network.interface.wan", "status"]);
        let state: Value = serde_json::from_str(&raw).unwrap();
        (state["up"] == false).then_some(())
    });
    sh(INIT, &["start"]);
    let first = single();
    let down = reason("wan_down");
    assert!(down["proposal"].is_null() && down["active"].is_null());
    assert!(sh("ls", &["-ld", RUNTIME]).starts_with("drwx------"));
    assert_eq!(ubus_status()["reason"], "wan_down");
    assert!(sh("ls", &["-l", STATUS]).starts_with("-rw-------"));
    println!("passed absent WAN");

    sh("ifup", &["wan"]);
    reason("healthy");
    assert_eq!(single(), first);
    sh(INIT, &["start"]);
    thread::sleep(Duration::from_secs(3));
    assert_eq!(single(), first, "a repeated start must be idempotent");
    println!("passed WAN return and repeated start");
    // Each start publishes a new generation, so read it only once the service is settled.
    let generation = fs::read_to_string(WAN).unwrap();
    assert!(generation.starts_with("up "));

    sh("ifup", &["lan"]);
    thread::sleep(Duration::from_secs(8));
    assert_eq!(fs::read_to_string(WAN).unwrap(), generation);
    println!("passed unrelated interface event");

    sh(INIT, &["restart"]);
    let second = eventually("restarted monitor", 60, || {
        Some(single()).filter(|p| *p != first)
    });
    println!("passed restart");

    lab.a.set([503; 3]);
    let confirmed = reason("confirmed");
    assert_eq!(confirmed["proposal"], "node-b");
    assert_eq!(confirmed["valid_for_s"], 10);
    assert_eq!(ubus_status()["proposal"], "node-b");
    println!("passed packaged recommendation");

    lab.a.set([204; 3]);
    reason("healthy");
    let sequence = status().unwrap()["sequence"].as_u64().unwrap();
    let hits = lab.a.hits().len();
    lab.a.set([SLOW; 3]);
    eventually("confirmation in progress", 60, || {
        (lab.a.hits().len() >= hits + 2).then_some(())
    });
    sh("ifup", &["wan"]);
    let changed = eventually("cancelled confirmation", 60, || {
        let now = status().filter(|s| s["sequence"].as_u64().unwrap() > sequence)?;
        assert!(now["proposal"].is_null(), "old generation proposed: {now}");
        Some(now)
    });
    assert_eq!(changed["reason"], "network_changed", "{changed}");
    lab.a.set([204; 3]);
    reason("healthy");
    assert_ne!(fs::read_to_string(WAN).unwrap(), generation);
    println!("passed reconnect during confirmation");

    sh("kill", &["-9", &second.to_string()]);
    let third = eventually("procd respawn", 60, || {
        Some(single()).filter(|p| *p != second)
    });
    // Its own report proves that it has read the configuration that is edited next.
    let _ = fs::remove_file(STATUS);
    reason("healthy");
    println!("passed crash and respawn");

    lab.config["manual_lock"] = json!(true);
    lab.write();
    let fourth = eventually("reload after configuration edit", 90, || {
        Some(single()).filter(|p| *p != third)
    });
    reason("manual_lock");
    assert_eq!(single(), fourth);
    println!("passed configuration edit");

    uci_enabled("0");
    gone();
    assert!(status().is_none(), "disabling left a stale status");
    assert_eq!(ubus_status(), json!({"reason":"no_snapshot"}));
    println!("passed UCI disable");

    uci_enabled("1");
    single();
    reason("manual_lock");
    // A monitor killed between create and rename leaves its private temporary file.
    fs::write(format!("{STATUS}.1.tmp"), "partial").unwrap();
    sh(INIT, &["stop"]);
    gone();
    let left: Vec<_> = fs::read_dir(RUNTIME)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert!(left.is_empty(), "stop left runtime files {left:?}");
    println!("passed stop");

    let kept = sh("sysupgrade", &["-l"]);
    assert!(kept.contains(CONFIG) && kept.contains(UCI), "{kept}");
    assert!(core.alive());
    assert!(before == neighbours(), "the service changed other settings");
    println!("passed sysupgrade list and unrelated settings");
}

fn edited() {
    let config: Value = serde_json::from_slice(&fs::read(CONFIG).unwrap()).unwrap();
    assert_eq!(config["request_limit"], EDITED_LIMIT);
    assert!(fs::read_to_string(UCI).unwrap().contains("enabled '1'"));
}

fn autostart() {
    edited();
    // The disposable CA from the previous stage is gone, so use a self-contained configuration.
    let mut config: Value = serde_json::from_slice(&fs::read(CONFIG).unwrap()).unwrap();
    config["ca_file"] = Value::Null;
    fs::write(CONFIG, config.to_string()).unwrap();
    sh(INIT, &["restart"]);
    single();
    eventually("first report", 90, status);
}

fn replace() {
    edited();
    let packages = Packages::find();
    let before = neighbours();
    let original = (single(), packages.version());
    let step = |file: &str, previous: &(u32, String)| {
        packages.install(file);
        let version = packages.version();
        assert_ne!(version, previous.1, "version did not change");
        let pid = eventually("monitor from the new package", 60, || {
            Some(single()).filter(|p| *p != previous.0)
        });
        edited();
        println!("passed {} to {version}", previous.1);
        (pid, version)
    };
    let upgraded = step(&packages.new, &original);
    let restored = step(&packages.old, &upgraded);
    assert_eq!(restored.1, original.1);

    uci_enabled("0");
    gone();
    packages.install(&packages.new);
    gone();
    println!("passed upgrade while disabled");
    uci_enabled("1");
    single();
    assert!(before == neighbours(), "an upgrade changed other settings");
}

fn remove() {
    let before = neighbours();
    single();
    Packages::find().remove();
    gone();
    for path in [BINARY, INIT, RUNTIME, "/usr/libexec/rpcd/v2rayorbit"] {
        assert!(!Path::new(path).exists(), "removal left {path}");
    }
    assert!(!sh("ls", &["/etc/rc.d"]).contains("v2rayorbit"));
    assert!(before == neighbours(), "removal changed other settings");
    for path in [CONFIG, UCI] {
        println!("retained {path}: {}", Path::new(path).exists());
    }
}

/// Cumulative user and system CPU time in clock ticks, then RSS and peak RSS in KiB.
fn usage(pid: u32) -> Option<(u64, u64, u64)> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let fields: Vec<_> = stat.rsplit_once(") ")?.1.split(' ').collect();
    let ticks = fields[11].parse::<u64>().ok()? + fields[12].parse::<u64>().ok()?;
    let text = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    Some((ticks, field(&text, "VmRSS:")?, field(&text, "VmHWM:")?))
}

fn field(text: &str, name: &str) -> Option<u64> {
    text.lines()
        .find_map(|l| l.trim_start().strip_prefix(name))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

fn received(interface: &str) -> u64 {
    fs::read_to_string(format!("/sys/class/net/{interface}/statistics/rx_bytes"))
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0)
}

/// One sample per minute. The Xray-only baseline and each profile get the same user request.
fn measure() {
    let profile = env::var("ORBIT_TEST_PROFILE").expect("ORBIT_TEST_PROFILE is required");
    let minutes: u64 = env::var("ORBIT_TEST_MINUTES").unwrap().parse().unwrap();
    let monitored = profile != "none";
    let mut lab = Lab::new(if monitored { &profile } else { "balanced" });
    lab.config["request_limit"] = json!(5000);
    let (root, xray) = (lab.workspace.0.clone(), xray());
    let core = Core::start(&root, &xray, lab.ports[0], "service-lab");
    let xray_pid = core.process.0.id();
    uci_enabled(if monitored { "1" } else { "0" });
    lab.write();
    sh(INIT, &["restart"]);
    let mut pid = monitored.then(single);
    let ca = reqwest::Certificate::from_pem(&fs::read(root.join("ca.pem")).unwrap()).unwrap();
    let user = |host: &str| {
        let url = format!("https://{host}/ready");
        let proxy = format!("socks5h://{HOST}:{}", lab.ports[3]);
        let client = reqwest::Client::builder()
            .proxy(reqwest::Proxy::all(proxy).unwrap())
            .tls_built_in_root_certs(false)
            .add_root_certificate(ca.clone())
            .pool_max_idle_per_host(0)
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async { client.get(url).send().await })
            .is_ok()
    };
    let vm = |name| field(&fs::read_to_string("/proc/vmstat").unwrap(), name).unwrap_or(0);
    let free = || {
        field(
            &fs::read_to_string("/proc/meminfo").unwrap(),
            "MemAvailable:",
        )
        .unwrap()
    };
    let start = Instant::now();
    let (xray_start, lo) = (usage(xray_pid).unwrap().0, received("lo"));
    let (wan, oom) = (received("eth1"), vm("oom_kill"));
    let outage = minutes / 3..minutes / 3 + (minutes / 24).max(1);
    let (mut ticks, mut last, mut peak, mut restarts) = (0, 0, 0, 0);
    let (mut requests, mut used, mut served, mut lowest) = (0, 0, 0, u64::MAX);
    let mut reasons = BTreeMap::<String, u64>::new();
    let mut xray_peak = 0;
    for minute in 0..minutes {
        let codes = [if outage.contains(&minute) { 503 } else { 204 }; 3];
        lab.a.set(codes);
        lab.b.set(codes);
        if minute == minutes * 2 / 3 {
            sh("ifup", &["wan"]);
        }
        served += u64::from(user(NAMES[(minute % 3) as usize]));
        let due = Duration::from_secs((minute + 1) * 60);
        thread::sleep(due.saturating_sub(start.elapsed()));
        let mut rss = 0;
        if monitored {
            let now = single();
            if pid != Some(now) {
                (pid, last) = (Some(now), 0);
                restarts += 1;
            }
            let (total, resident, high) = usage(now).unwrap();
            ticks += total - last;
            (last, rss, peak) = (total, resident, peak.max(high));
            if let Some(report) = status() {
                let count = report["requests_used"].as_u64().unwrap();
                requests += if count >= used { count - used } else { count };
                used = count;
                let reason = report["reason"].as_str().unwrap().to_owned();
                *reasons.entry(reason).or_default() += 1;
            }
        }
        let (xray_ticks, _, high) = usage(xray_pid).unwrap();
        xray_peak = xray_peak.max(high);
        lowest = lowest.min(free());
        println!(
            "SAMPLE {},{rss},{ticks},{},{},{},{requests}",
            minute + 1,
            xray_ticks - xray_start,
            free(),
            received("lo") - lo
        );
    }
    // Linux reports these counters in USER_HZ, which is 100 on every supported target.
    let percent = |t: u64| t as f64 / start.elapsed().as_secs_f64();
    let xray_cpu = percent(usage(xray_pid).unwrap().0 - xray_start);
    println!(
        "SUMMARY {}",
        json!({
            "profile":profile,"minutes":minutes,"monitor_peak_rss_kib":peak,
            "monitor_cpu_percent":percent(ticks),"xray_peak_rss_kib":xray_peak,
            "xray_cpu_percent":xray_cpu,"lowest_available_kib":lowest,
            "loopback_bytes":received("lo") - lo,"wan_bytes":received("eth1") - wan,
            "monitor_requests":requests,"user_requests_answered":served,
            "restarts":restarts,"oom_kills":vm("oom_kill") - oom,"reasons":reasons,
            "binary_bytes":fs::metadata(BINARY).map(|m| m.len()).unwrap_or(0)
        })
    );
    drop(core);
}

/// Alternate two locally supplied release binaries on the same core and responders.
/// Report monitor cycle time (excludes startup and file publication).
fn latency() {
    let lab = Lab::new("fast");
    let (root, xray) = (lab.workspace.0.clone(), xray());
    let _core = Core::start(&root, &xray, lab.ports[0], "service-lab");
    let conf = root.join("latency.json");
    let silent = TcpListener::bind((HOST, 0)).unwrap();
    let dir = PathBuf::from(env::var_os("ORBIT_TEST_PACKAGES").unwrap());
    for mode in ["healthy", "silent", "confirmed"] {
        let mut cfg = lab.config.clone();
        cfg["wan_file"] = Value::Null;
        if mode == "silent" {
            cfg["api_port"] = json!(silent.local_addr().unwrap().port());
        }
        if mode == "confirmed" {
            lab.a.set([503; 3]);
        }
        fs::write(&conf, cfg.to_string()).unwrap();
        let mut times = [Vec::new(), Vec::new()];
        for i in 0..10 {
            for j in [i % 2, 1 - i % 2] {
                let program = dir.join(["before", "after"][j]);
                let raw = sh(program.to_str().unwrap(), &["once", conf.to_str().unwrap()]);
                let r: Value = serde_json::from_str(&raw).unwrap();
                let confirmed = mode == "confirmed";
                assert_eq!(r["reason"], if confirmed { "confirmed" } else { "healthy" });
                assert_eq!(r["requests_used"], if confirmed { 10 } else { 2 });
                times[j].push(r["duration_ms"].as_u64().unwrap());
            }
        }
        println!("LATENCY {mode} {}", json!(times));
    }
}
