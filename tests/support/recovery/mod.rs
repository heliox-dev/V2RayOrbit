//! Supervise real worker processes and a private two-proxy Xray fixture.
//! No worker takes a user-supplied Xray endpoint.
mod supervisor;
mod worker;
use super::*;
use reqwest::{Certificate, Client, Proxy, redirect::Policy};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::runtime::Runtime;
use tonic::transport::Channel;
use v2rayorbit::recovery::*;
use worker::{CONTROL, GUARD, Op, Reply, Request, held, publish};

fn wait_until(mut condition: impl FnMut() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(
            start.elapsed() < Duration::from_secs(12),
            "worker barrier timeout"
        );
        thread::sleep(Duration::from_millis(10));
    }
}

fn approved(core: &Value, group: &str) -> bool {
    let nodes = &core["outbounds"];
    let bal = &core["routing"]["balancers"][0];
    nodes[0]["protocol"] == "blackhole"
        && bal["tag"] == group
        && bal["fallbackTag"] == "node-a"
        && bal["selector"] == json!(["node-a", "node-b"])
        && nodes.as_array().is_some_and(|all| {
            let paths: Vec<_> = all
                .iter()
                .filter(|n| {
                    n["tag"]
                        .as_str()
                        .is_some_and(|t| t.starts_with("node-a") || t.starts_with("node-b"))
                })
                .collect();
            paths.len() == 2
                && paths.iter().zip(["node-a", "node-b"]).all(|(p, tag)| {
                    p["tag"] == tag && p["protocol"] == "socks" && p["settings"]["address"] == HOST
                })
        })
}

fn client(root: &Path, port: u16) -> Client {
    Client::builder()
        .no_proxy()
        .proxy(Proxy::all(format!("socks5h://{HOST}:{port}")).unwrap())
        .tls_built_in_root_certs(false)
        .add_root_certificate(
            Certificate::from_pem(&fs::read(root.join("ca.pem")).unwrap()).unwrap(),
        )
        .pool_max_idle_per_host(0)
        .redirect(Policy::none())
        .retry(reqwest::retry::never())
        .timeout(Duration::from_secs(2))
        .build()
        .unwrap()
}

struct Fixture<'a> {
    core: Core<'a>,
    channel: Channel,
    rt: Runtime,
    a: Responder,
    b: Responder,
    current: Client,
    primary: Client,
    config: Vec<u8>,
    original: Vec<u8>,
}

impl Fixture<'_> {
    fn selection(&mut self) -> Option<Selection> {
        let tag = self.rt.block_on(self.core.read_tag(&self.channel))?;
        Some(match tag.as_str() {
            "" => Selection::Automatic,
            "node-a" => Selection::Primary,
            "node-b" => Selection::Spare,
            _ => Selection::Other,
        })
    }

    fn probe(&self, pinned: bool, host: usize) -> (Selection, u16) {
        let hits = || (self.a.hits().len(), self.b.hits().len());
        let before = hits();
        let http = if pinned { &self.primary } else { &self.current };
        let request = http.get(format!("https://{}/ready", NAMES[host]));
        let code = self
            .rt
            .block_on(async { request.send().await })
            .unwrap()
            .status()
            .as_u16();
        let after = hits();
        let path = match (after.0 - before.0, after.1 - before.1) {
            (1, 0) => Selection::Primary,
            (0, 1) => Selection::Spare,
            _ => panic!("unexpected path"),
        };
        (path, code)
    }

    fn confirm(&mut self) {
        self.a.set([503; 3]);
        self.b.set([204; 3]);
        assert_eq!(self.selection(), Some(Selection::Automatic));
        assert_eq!(self.probe(false, 0), (Selection::Primary, 503));
        let root = self.core.root;
        let config = root.join("monitor.json");
        fs::write(&config, &self.config).unwrap();
        fs::write(root.join("wan"), "up 1").unwrap();
        let monitor = env::var_os("ORBIT_TEST_MONITOR").unwrap_or_else(|| MONITOR.into());
        let output = Process::capture(Command::new(monitor).arg("once").arg(config));
        let report: Value = serde_json::from_str(&output).unwrap();
        assert_eq!(report["reason"], "confirmed");
        assert_eq!(report["proposal"], "node-b");
        assert_eq!(report["valid_for_s"], 10);
        assert!(self.unchanged());
    }

    fn unchanged(&self) -> bool {
        let root = self.core.root;
        fs::read(root.join("core.json")).ok().as_ref() == Some(&self.original)
            && fs::read(root.join("monitor.json")).ok().as_ref() == Some(&self.config)
    }
}

pub fn run() {
    if let Ok(role) = env::var("ORBIT_LAB_ROLE") {
        return worker::run(role, PathBuf::from(env::var_os("ORBIT_LAB_DIR").unwrap()));
    }
    let workspace = Workspace::named("recovery");
    let root = &workspace.0;
    let xray = fs::canonicalize(env::var_os("XRAY_BIN").expect("XRAY_BIN required")).unwrap();
    let tls = certificates(root);
    let a = Responder::new(tls.clone());
    let b = Responder::new(tls);
    let reserved = [(); 6].map(|_| TcpListener::bind((HOST, 0)).unwrap());
    let [api, first, second, current, local_a, local_b] =
        reserved.each_ref().map(|s| s.local_addr().unwrap().port());
    let group = format!("recovery-{}-{api}", std::process::id());
    let cfg = json!({
        "api_port":api,"active_inbound":"current","balancer":group,
        "active":{"socks_port":first,"inbound":"probe-a","outbound":"node-a"},
        "spare":{"socks_port":second,"inbound":"probe-b","outbound":"node-b"},
        "wan_file":root.join("wan"),"ca_file":root.join("ca.pem"),"timeout_ms":2000,
        "targets":NAMES.map(|n|format!("https://{n}/ready"))
    });
    let core = json!({
        "log":{"loglevel":"error"},
        "api":{"tag":"api","listen":format!("{HOST}:{api}"),"services":["RoutingService","ObservatoryService"]},
        "observatory":{"subjectSelector":["node-a"],"probeURL":format!("https://{HOST}:{}/",a.port),"probeInterval":"60s"},
        "inbounds":([(first,"probe-a"),(second,"probe-b"),(current,"current"),(local_a,"local-a"),(local_b,"local-b")].map(|(port,tag)|json!({
            "listen":HOST,"port":port,"protocol":"socks","tag":tag,"settings":{"auth":"noauth","udp":false}
        }))),
        "outbounds":[
            {"tag":"deny","protocol":"blackhole"},
            {"tag":"node-a","protocol":"socks","settings":{"address":HOST,"port":local_a}},
            {"tag":"node-b","protocol":"socks","settings":{"address":HOST,"port":local_b}},
            {"tag":"tls-a","protocol":"freedom","settings":{"redirect":format!("{HOST}:{}",a.port)}},
            {"tag":"tls-b","protocol":"freedom","settings":{"redirect":format!("{HOST}:{}",b.port)}}
        ],
        "routing":{"balancers":[{"tag":group,"selector":["node-a","node-b"],
            "strategy":{"type":"leastPing"},"fallbackTag":"node-a"}],"rules":[
            {"type":"field","inboundTag":["current"],"balancerTag":group},
            {"type":"field","inboundTag":["probe-a"],"outboundTag":"node-a"},
            {"type":"field","inboundTag":["probe-b"],"outboundTag":"node-b"},
            {"type":"field","inboundTag":["local-a"],"outboundTag":"tls-a"},
            {"type":"field","inboundTag":["local-b"],"outboundTag":"tls-b"}
        ]}
    });
    assert!(approved(&core, &group));
    for tag in [json!("tls-a"), json!("api"), json!("other"), Value::Null] {
        let mut bad = core.clone();
        bad["routing"]["balancers"][0]["fallbackTag"] = tag;
        assert!(!approved(&bad, &group));
    }
    let mut bad = core.clone();
    bad["outbounds"][2]["protocol"] = json!("freedom");
    assert!(!approved(&bad, &group));
    let original = core.to_string().into_bytes();
    fs::write(root.join("core.json"), &original).unwrap();
    drop(reserved);
    let core = Core::start(root, &xray, api, &group);
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let mut lab = Fixture {
        core,
        channel: rt.block_on(trial::connect(api)),
        rt,
        a,
        b,
        current: client(root, current),
        primary: client(root, first),
        config: cfg.to_string().into_bytes(),
        original,
    };
    supervisor::exercise(&mut lab);
    assert!(lab.unchanged() && lab.core.alive());
}
