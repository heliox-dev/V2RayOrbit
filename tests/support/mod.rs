pub mod recovery;
#[cfg(target_os = "linux")]
pub mod service;
pub mod trial;
use rustls::{
    ServerConfig, ServerConnection, StreamOwned,
    pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

pub const HOST: &str = "127.0.0.1";
pub const NAMES: [&str; 3] = ["a.example.test", "b.example.test", "c.example.test"];
pub const SLOW: u16 = 0;
pub const MONITOR: &str = env!("CARGO_BIN_EXE_v2rayorbit");

pub struct Workspace(pub PathBuf);
impl Workspace {
    pub fn new() -> Self {
        Self::named("lab")
    }
    pub fn named(name: &str) -> Self {
        let dir = env::temp_dir().join(format!("v2rayorbit-{name}-{}", std::process::id()));
        let builder = fs::DirBuilder::new();
        #[cfg(unix)]
        let builder = {
            use std::os::unix::fs::DirBuilderExt;
            let mut builder = builder;
            builder.mode(0o700);
            builder
        };
        builder.create(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub struct Process(pub Child);
impl Process {
    // Only for the small, bounded lab report and single-balancer CLI output.
    pub fn capture(cmd: &mut Command) -> String {
        let mut process = Self::start(cmd.stdout(Stdio::piped()));
        assert!(process.wait().success());
        let mut text = String::new();
        process
            .0
            .stdout
            .take()
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        text
    }
    pub fn start(cmd: &mut Command) -> Self {
        Self(cmd.spawn().unwrap())
    }
    pub fn wait(&mut self) -> ExitStatus {
        let start = Instant::now();
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                return status;
            }
            assert!(
                start.elapsed() < Duration::from_secs(16),
                "child process timed out"
            );
            thread::sleep(Duration::from_millis(10));
        }
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub struct Core<'a> {
    root: &'a Path,
    xray: &'a Path,
    api: u16,
    group: &'a str,
    process: Process,
    instance: u64,
}

impl<'a> Core<'a> {
    pub fn start(root: &'a Path, xray: &'a Path, api: u16, group: &'a str) -> Self {
        let process = Process::start(
            Command::new(xray)
                .args(["run", "-config"])
                .arg(root.join("core.json"))
                .current_dir(root)
                .stdout(Stdio::null()),
        );
        let mut core = Self {
            root,
            xray,
            api,
            group,
            process,
            instance: 1,
        };
        let ready = (0..400).any(|_| {
            assert!(core.alive(), "Xray exited");
            if TcpStream::connect((HOST, api)).is_ok() {
                return true;
            }
            thread::sleep(Duration::from_millis(50));
            false
        });
        assert!(ready, "Xray startup timed out");
        assert!(
            core.selection().is_empty(),
            "expected a private automatic group"
        );
        core
    }

    pub fn alive(&mut self) -> bool {
        matches!(self.process.0.try_wait(), Ok(None))
    }

    fn restart(&mut self) {
        self.process.0.kill().unwrap();
        self.process.wait();
        let next = self.instance + 1;
        *self = Self::start(self.root, self.xray, self.api, self.group);
        self.instance = next;
    }

    fn cli(&self, method: &str) -> Command {
        let mut cmd = Command::new(self.xray);
        cmd.args([
            "api",
            method,
            &format!("--server={HOST}:{}", self.api),
            "--timeout=2",
        ]);
        cmd
    }

    pub fn select(&mut self, target: &str) {
        assert!(self.alive());
        assert!(
            Process::start(self.cli("bo").args(["-b", self.group, target]))
                .wait()
                .success()
        );
    }

    fn selection(&mut self) -> String {
        assert!(self.alive());
        let output = Process::capture(self.cli("bi").arg(self.group));
        let mut lines = output.lines();
        assert_eq!(lines.next().map(str::trim), Some("- Selecting Override:"));
        let row = lines.next().unwrap().trim_start();
        row.strip_prefix('1').unwrap().trim().to_owned()
    }
}

/// Two direct Xray paths to separate responders, with a pinned probe inbound for each.
pub fn two_paths(
    root: &Path,
    [api, first, second, current]: [u16; 4],
    a: &Responder,
    b: &Responder,
    group: &str,
) -> (Value, Value) {
    let cfg = json!({
        "api_port":api,"active_inbound":"current","balancer":group,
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
        "routing":{"balancers":[{"tag":group,"selector":["node-"],
            "strategy":{"type":"leastPing"},"fallbackTag":"node-a"}],"rules":[
            {"type":"field","inboundTag":["current"],"balancerTag":group},
            {"type":"field","inboundTag":["probe-a"],"outboundTag":"node-a"},
            {"type":"field","inboundTag":["probe-b"],"outboundTag":"node-b"}
        ]}
    });
    (cfg, core)
}

pub fn certificates(root: &Path) -> Arc<ServerConfig> {
    if let Some(dir) = env::var_os("ORBIT_TEST_CERTS") {
        for name in ["leaf.pem", "leaf.key", "ca.pem"] {
            fs::copy(Path::new(&dir).join(name), root.join(name)).unwrap();
        }
    } else {
        generate_certificates(root);
    }
    let cert = CertificateDer::from_pem_file(root.join("leaf.pem")).unwrap();
    let key = PrivateKeyDer::from_pem_file(root.join("leaf.key")).unwrap();
    server_tls(cert, key)
}

fn generate_certificates(root: &Path) {
    let openssl = |args: &[&str]| {
        let result = Command::new(env::var_os("OPENSSL").unwrap_or_else(|| "openssl".into()))
            .current_dir(root)
            .args(args)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    };
    fs::write(
        root.join("openssl.conf"),
        "[req]\ndistinguished_name=dn\n[dn]\n",
    )
    .unwrap();
    let domains = NAMES.map(|n| format!("DNS:{n}")).join(",");
    fs::write(root.join("extensions"),format!("subjectAltName={domains}\nbasicConstraints=critical,CA:FALSE\nextendedKeyUsage=serverAuth\n")).unwrap();
    for (cn, key, extra) in [
        (
            "/CN=local",
            "local.key",
            &[
                "-x509",
                "-days",
                "1",
                "-out",
                "ca.pem",
                "-addext",
                "basicConstraints=critical,CA:TRUE",
            ][..],
        ),
        ("/CN=leaf", "leaf.key", &["-out", "leaf.csr"][..]),
    ] {
        let mut args = vec![
            "req",
            "-config",
            "openssl.conf",
            "-new",
            "-nodes",
            "-subj",
            cn,
            "-newkey",
            "rsa:2048",
            "-keyout",
            key,
        ];
        args.extend_from_slice(extra);
        openssl(&args);
    }
    openssl(&[
        "x509",
        "-req",
        "-in",
        "leaf.csr",
        "-CA",
        "ca.pem",
        "-CAkey",
        "local.key",
        "-CAcreateserial",
        "-out",
        "leaf.pem",
        "-days",
        "1",
        "-extfile",
        "extensions",
    ]);
}

fn server_tls(cert: CertificateDer<'static>, key: PrivateKeyDer<'static>) -> Arc<ServerConfig> {
    // Match the monitor's existing ring backend in this loopback-only fixture.
    #[allow(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    Arc::new(
        ServerConfig::builder_with_provider(provider.into())
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![cert], key)
            .unwrap(),
    )
}

struct State {
    codes: [u16; 3],
    hits: Vec<String>,
}
pub struct Responder {
    pub port: u16,
    state: Arc<Mutex<State>>,
    worker: Option<thread::JoinHandle<()>>,
    stop: Arc<std::sync::atomic::AtomicBool>,
}

impl Responder {
    pub fn new(tls: Arc<ServerConfig>) -> Self {
        let socket = TcpListener::bind((HOST, 0)).unwrap();
        let port = socket.local_addr().unwrap().port();
        let state = Arc::new(Mutex::new(State {
            codes: [204; 3],
            hits: vec![],
        }));
        let shared = state.clone();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let done = stop.clone();
        let worker = thread::spawn(move || {
            for stream in socket.incoming().flatten() {
                if done.load(std::sync::atomic::Ordering::Acquire) {
                    break;
                }
                let state = shared.clone();
                let tls = tls.clone();
                thread::spawn(move || {
                    // Observatory intentionally rejects our CA. Ignore aborted handshakes.
                    let _ = respond(stream, tls, state);
                });
            }
        });
        Self {
            port,
            state,
            worker: Some(worker),
            stop,
        }
    }
    pub fn set(&self, codes: [u16; 3]) {
        self.state.lock().unwrap().codes = codes;
    }
    pub fn hits(&self) -> Vec<String> {
        self.state.lock().unwrap().hits.clone()
    }
    pub fn wait_for_hit(&self, before: usize) {
        for _ in 0..300 {
            if self.hits().len() > before {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("request did not arrive");
    }
}
impl Drop for Responder {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Release);
        if TcpStream::connect((HOST, self.port)).is_ok() {
            let _ = self.worker.take().unwrap().join();
        }
    }
}

fn respond(socket: TcpStream, tls: Arc<ServerConfig>, state: Arc<Mutex<State>>) -> io::Result<()> {
    socket.set_read_timeout(Some(Duration::from_secs(3)))?;
    let conn = ServerConnection::new(tls).unwrap();
    let mut stream = StreamOwned::new(conn, socket);
    let mut reader = BufReader::new(&mut stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    if !line.starts_with("GET /ready ") {
        return Ok(());
    }
    let mut host = None;
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Ok(());
        }
        if line == "\r\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("host")
        {
            host = NAMES.iter().position(|&n| n == value.trim());
        }
    }
    let Some(i) = host else { return Ok(()) };
    let code = {
        let mut s = state.lock().unwrap();
        s.hits.push(NAMES[i].to_owned());
        s.codes[i]
    };
    if code == SLOW {
        thread::sleep(Duration::from_secs(2));
        return Ok(());
    }
    let location = if code == 302 {
        "Location: https://c.example.test/ready\r\n"
    } else {
        ""
    };
    write!(
        stream,
        "HTTP/1.1 {code} Lab\r\n{location}Content-Length: 0\r\nConnection: close\r\n\r\n"
    )?;
    stream.flush()
}
