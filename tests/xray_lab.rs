//! End-to-end tests against a private, disposable Xray process.
mod support;
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{BufRead, BufReader},
    net::{TcpListener, TcpStream},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};
use support::*;

#[test]
#[ignore = "set XRAY_BIN to an official Xray executable and install OpenSSL 3"]
fn loopback() {
    let workspace = Workspace::new();
    let root = &workspace.0;
    let xray = fs::canonicalize(env::var_os("XRAY_BIN").expect("XRAY_BIN is required")).unwrap();
    let tls = certificates(root);
    let a = Responder::new(tls.clone());
    let b = Responder::new(tls);
    let reserved = [(); 4].map(|_| TcpListener::bind((HOST, 0)).unwrap());
    let [api, first, second, current] = reserved.each_ref().map(|s| s.local_addr().unwrap().port());
    let cfg = json!({
        "api_port":api,"active_inbound":"current","balancer":"lab",
        "active":{"socks_port":first,"inbound":"probe-a","outbound":"node-a"},
        "spare":{"socks_port":second,"inbound":"probe-b","outbound":"node-b"},
        "ca_file":root.join("ca.pem"),"timeout_ms":1000,
        "targets":NAMES.map(|n|format!("https://{n}/ready"))
    });
    let core = json!({
        "log":{"loglevel":"warning"},
        "api":{"tag":"api","listen":format!("{HOST}:{api}"),"services":["RoutingService","ObservatoryService"]},
        "observatory":{"subjectSelector":["node-a"],"probeURL":format!("https://{HOST}:{}/",a.port),"probeInterval":"60s"},
        "inbounds":([(first,"probe-a"),(second,"probe-b"),(current,"current")].map(|(port,tag)|json!({
            "listen":HOST,"port":port,"protocol":"socks","tag":tag,"settings":{"auth":"noauth","udp":false}
        }))),
        "outbounds":([("node-a",a.port),("node-b",b.port)].map(|(tag,port)|json!({
            "tag":tag,"protocol":"freedom","settings":{"redirect":format!("{HOST}:{port}")}
        }))),
        "routing":{"balancers":[{"tag":"lab","selector":["node-"],
            "strategy":{"type":"leastPing"},"fallbackTag":"node-a"}],"rules":[
            {"type":"field","inboundTag":["current"],"balancerTag":"lab"},
            {"type":"field","inboundTag":["probe-a"],"outboundTag":"node-a"},
            {"type":"field","inboundTag":["probe-b"],"outboundTag":"node-b"}
        ]}
    });
    let path = root.join("core.json");
    let conf = root.join("monitor.json");
    let state = root.join("state.json");
    fs::write(&path, core.to_string()).unwrap();
    drop(reserved);
    let mut proc = Process::start(
        Command::new(&xray)
            .args(["run", "-config"])
            .arg(&path)
            .current_dir(root)
            .stdout(Stdio::null()),
    );
    let ready = (0..100).any(|_| {
        assert!(proc.0.try_wait().unwrap().is_none(), "Xray exited");
        if TcpStream::connect((HOST, api)).is_ok() {
            return true;
        }
        thread::sleep(Duration::from_millis(50));
        false
    });
    assert!(ready, "Xray startup timed out");
    let configure = |changes: Value| {
        let mut data = cfg.clone();
        data.as_object_mut()
            .unwrap()
            .extend(changes.as_object().unwrap().clone());
        fs::write(&conf, data.to_string()).unwrap();
    };
    let once = || Process::start(Command::new(MONITOR).arg("once").arg(&conf).arg(&state));
    let read = || {
        let raw = fs::read_to_string(&state).unwrap();
        assert!(!raw.contains(".example.test") && !raw.contains("ca.pem"));
        serde_json::from_str::<Value>(&raw).unwrap()
    };
    let case = |name: &str, reason: &str, changes: Value| {
        configure(changes);
        assert!(once().wait().success(), "{name}");
        let result = read();
        assert_eq!(result["reason"], reason, "{name}: {result}");
        assert_eq!(
            result["proposal"],
            if reason == "confirmed" {
                json!("node-b")
            } else {
                Value::Null
            }
        );
        println!("passed {name}");
        result
    };
    let result = case("separate paths", "healthy", json!({}));
    assert_eq!(result["spare"]["result"], "verified");
    assert_eq!(a.hits(), [NAMES[0]]);
    assert_eq!(a.hits(), b.hits());
    a.set([503; 3]);
    let result = case("verified spare", "confirmed", json!({}));
    assert_eq!(result["rounds"].as_array().unwrap().len(), 2);
    assert_eq!(result["requests_used"], 10);
    assert_eq!(result["hints"][0]["alive"], false, "{result}");
    println!("passed native observatory");
    assert_eq!(a.hits(), b.hits());
    assert_eq!(a.hits().len(), 6);
    case("no route API", "route_unknown", json!({"api_port":null}));
    case(
        "no active binding",
        "route_unknown",
        json!({"active_inbound":null}),
    );
    case(
        "unknown group",
        "route_unknown",
        json!({"balancer":"missing"}),
    );
    // Exercise the real wire contract independently with Xray's own CLI.
    let select = |target: &str| {
        let mut cmd = Command::new(&xray);
        cmd.args([
            "api",
            "bo",
            &format!("--server={HOST}:{api}"),
            "-b",
            "lab",
            target,
        ]);
        assert!(Process::start(&mut cmd).wait().success());
    };
    select("node-a");
    case("native manual selection", "override_present", json!({}));
    select("-r");
    let mut wrong = cfg["active"].clone();
    wrong["outbound"] = json!("other");
    case("wrong route", "route_mismatch", json!({"active":wrong}));
    case("manual lock", "manual_lock", json!({"manual_lock":true}));
    case(
        "insufficient pair budget",
        "budget_exhausted",
        json!({"request_limit":3}),
    );
    case("no budget", "budget_exhausted", json!({"request_limit":0}));
    case("untrusted CA", "shared_failure", json!({"ca_file":null}));
    b.set([503; 3]);
    case("shared failure", "shared_failure", json!({}));
    b.set([204; 3]);
    a.set([200, 204, 204]);
    case("login page", "inconclusive", json!({}));
    a.set([302, 204, 204]);
    case("redirect", "inconclusive", json!({}));
    a.set([503, 204, 503]);
    case("third destination breaks tie", "confirmed", json!({}));
    a.set([SLOW, 204, 204]);
    let result = case(
        "deadline",
        "manual_lock",
        json!({"manual_lock":true,"timeout_ms":400}),
    );
    assert_eq!(result["active"]["result"], "timeout");
    configure(json!({"manual_lock":true}));
    let hits = a.hits().len();
    let mut pending = once();
    a.wait_for_hit(hits);
    configure(json!({}));
    assert_eq!(pending.wait().code(), Some(1));
    let invalidated = read();
    assert_eq!(invalidated["reason"], "stale");
    assert!(invalidated["proposal"].is_null());
    println!("passed configuration changed");
    let wan = root.join("wan");
    case("missing WAN state", "wan_down", json!({"wan_file":wan}));
    fs::write(&wan, "up 1").unwrap();
    configure(json!({"wan_file":wan}));
    let hits = a.hits().len();
    let mut watcher = Process::start(
        Command::new(MONITOR)
            .arg("watch")
            .arg(&conf)
            .stdout(Stdio::piped()),
    );
    let output = watcher.0.stdout.take().unwrap();
    let (send, recv) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(output).lines().take(2) {
            if send.send(line.unwrap()).is_err() {
                break;
            }
        }
    });
    a.wait_for_hit(hits);
    fs::write(&wan, "up 2").unwrap();
    a.set([204; 3]);
    for reason in ["network_changed", "healthy"] {
        let row = recv.recv_timeout(Duration::from_secs(7)).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&row).unwrap()["reason"],
            reason,
            "{row}"
        );
    }
    drop(watcher);
    println!("passed cancel stale checks and recover");
    trial::exercise(
        root,
        api,
        current,
        &a,
        &b,
        || case("fresh trial decision", "confirmed", json!({"wan_file":wan})),
        select,
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(path).unwrap()).unwrap(),
        core
    );
    assert!(proc.0.try_wait().unwrap().is_none());
}
