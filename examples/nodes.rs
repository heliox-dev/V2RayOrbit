//! Offline node catalog prototype. Never print the input or the child diagnostics.
#![forbid(unsafe_code)]
#[path = "nodes/store.rs"]
mod store;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    env,
    io::{self, Read, Write},
    path::Path,
    process::{Command, ExitCode, Stdio},
};

const LIMIT: u64 = 64 * 1024;
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    version: u8,
    selected: String,
    nodes: Vec<Node>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Node {
    id: String,
    host: String,
    port: u16,
    auth: Auth,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Auth {
    Vless(String),
    Trojan(String),
}

fn hostname(s: &str) -> bool {
    s.len() <= 253
        && s.contains('.')
        && s.rsplit('.')
            .next()
            .is_some_and(|t| t.bytes().any(|b| b.is_ascii_alphabetic()))
        && s.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

impl Node {
    fn valid(&self) -> bool {
        (1..=32).contains(&self.id.len())
            && self
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            && self.port != 0
            && hostname(&self.host)
            && match &self.auth {
                Auth::Vless(s) => {
                    s.len() == 36
                        && s.bytes().enumerate().all(|(i, b)| {
                            if matches!(i, 8 | 13 | 18 | 23) {
                                b == b'-'
                            } else {
                                b.is_ascii_hexdigit()
                            }
                        })
                }
                Auth::Trojan(s) => {
                    (1..=256).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_graphic())
                }
            }
    }

    fn config(&self) -> Value {
        let (protocol, settings) = match &self.auth {
            Auth::Vless(id) => (
                "vless",
                json!({"address":self.host,"port":self.port,"id":id,"encryption":"none"}),
            ),
            Auth::Trojan(password) => (
                "trojan",
                json!({"address":self.host,"port":self.port,"password":password}),
            ),
        };
        json!({
            "log":{"loglevel":"none"},
            "inbounds":[{"listen":"127.0.0.1","port":10808,"protocol":"socks","settings":{"udp":false}}],
            "outbounds":[{"tag":"selected","protocol":protocol,"settings":settings,
              "streamSettings":{"network":"tcp","security":"tls","tlsSettings":{"serverName":self.host}}}]
        })
    }
}

fn parse(input: impl Read) -> Result<Catalog> {
    let mut bytes = Vec::new();
    input
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "cannot read catalog")?;
    if bytes.len() as u64 > LIMIT {
        return Err("catalog exceeds 64 KiB");
    }
    let catalog: Catalog = serde_json::from_slice(&bytes).map_err(|_| "invalid catalog format")?;
    validate(&catalog)?;
    Ok(catalog)
}

fn validate(catalog: &Catalog) -> Result<()> {
    if catalog.version != 1 || !(1..=64).contains(&catalog.nodes.len()) {
        return Err("invalid version or node count");
    }
    let mut ids = BTreeSet::new();
    for node in &catalog.nodes {
        if !node.valid() {
            return Err("invalid node");
        }
        if !ids.insert(&node.id) {
            return Err("duplicate node ID");
        }
    }
    if !ids.contains(&catalog.selected) {
        return Err("selected node missing");
    }
    Ok(())
}

fn test(core: &Path, node: &Node) -> Result<()> {
    if !core.is_absolute() {
        return Err("absolute Xray path required");
    }
    // Older OpenWrt feeds predate the flat outbound format.
    let version = Command::new(core)
        .arg("version")
        .stdin(Stdio::null())
        .output()
        .map_err(|_| "Xray unavailable")?;
    if !version.status.success() || !version.stdout.starts_with(b"Xray ") {
        return Err("unrecognized Xray version");
    }
    let mut config = node.config();
    if version.stdout.starts_with(b"Xray 25.1.30 ") {
        let settings = &mut config["outbounds"][0]["settings"];
        *settings = match &node.auth {
            Auth::Vless(id) => {
                json!({"vnext":[{"address":node.host,"port":node.port,"users":[{"id":id,"encryption":"none"}]}]})
            }
            Auth::Trojan(_) => json!({"servers":[settings.take()]}),
        };
    }
    let mut child = Command::new(core)
        .args(["run", "-test", "-format", "json", "-config", "stdin:"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Xray unavailable")?;
    let sent = child
        .stdin
        .take()
        .is_some_and(|mut pipe| pipe.write_all(config.to_string().as_bytes()).is_ok());
    let accepted = child.wait().is_ok_and(|s| s.success());
    if sent && accepted {
        Ok(())
    } else {
        Err("Xray configuration check failed")
    }
}

fn run() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let core = match args.as_slice() {
        [cmd, dir, rest @ ..] if cmd == "store" => return store::run(Path::new(dir), rest),
        [cmd] if cmd == "check" => None,
        [cmd, path] if cmd == "test" => Some(Path::new(path)),
        _ => {
            return Err(
                "usage: nodes check | test ABSOLUTE_XRAY_PATH | store DIR init|add|edit|delete|select|list|test|rollback|purge",
            );
        }
    };
    let catalog = parse(io::stdin().lock())?;
    if let Some(core) = core {
        for node in &catalog.nodes {
            test(core, node)?;
        }
        println!("Xray accepted all configurations");
    }
    let selected = catalog
        .nodes
        .iter()
        .position(|n| n.id == catalog.selected)
        .ok_or("selected node missing")?;
    println!(
        "valid catalog: {} nodes, selected entry {}",
        catalog.nodes.len(),
        selected + 1
    );
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE: &str = include_str!("nodes.json");

    #[test]
    fn isolated_outbounds() {
        let c = parse(SAMPLE.as_bytes()).unwrap();
        for (n, proto) in c.nodes.iter().zip(["vless", "trojan"]) {
            let config = n.config();
            assert_eq!(config["inbounds"][0]["listen"], "127.0.0.1");
            assert_eq!(config["outbounds"].as_array().unwrap().len(), 1);
            let out = &config["outbounds"][0];
            assert_eq!(out["protocol"], proto);
            assert_eq!(out["settings"]["address"], n.host);
            assert_eq!(out["settings"]["port"], n.port);
            assert_eq!(out["streamSettings"]["security"], "tls");
            assert_eq!(
                out["streamSettings"]["tlsSettings"],
                json!({"serverName":n.host})
            );
            assert!(!config.to_string().contains(if proto == "vless" {
                "synthetic-test-only"
            } else {
                "12345678-"
            }));
        }
    }

    #[test]
    fn rejects_invalid_catalogs_without_input_in_errors() {
        for raw in [
            SAMPLE.replace("backup", "primary"),
            SAMPLE.replacen("primary", "missing", 1),
            SAMPLE.replace("443", "0"),
            SAMPLE.replace("443", "65536"),
            SAMPLE.replace("a.example.test", "127.0.0.1"),
            SAMPLE.replace("a.example.test", "https://a.example.test"),
            SAMPLE.replace("a.example.test", "a..test"),
            SAMPLE.replace("12345678-", "invalid-"),
            SAMPLE.replace("synthetic-test-only", ""),
            SAMPLE.replace("trojan", "unknown"),
            SAMPLE.replace("\"version\": 1", "\"version\": 2"),
            SAMPLE.replace("\"version\": 1", "\"version\": 1, \"version\": 1"),
            SAMPLE.replace("\"port\": 443", "\"port\": 443, \"allowInsecure\": true"),
            format!("{SAMPLE}{}", " ".repeat(LIMIT as usize)),
        ] {
            let error = parse(raw.as_bytes()).err().expect("expected rejection");
            assert!(!error.contains("synthetic") && !error.contains("example.test"));
        }
    }

    #[test]
    fn enforce_node_limit() {
        let mut v: Value = serde_json::from_str(SAMPLE).unwrap();
        let mut nodes = vec![];
        for i in 0..65 {
            let mut n = v["nodes"][0].clone();
            n["id"] = json!(format!("node{i}"));
            nodes.push(n);
        }
        v["selected"] = json!("node63");
        v["nodes"] = Value::Array(nodes);
        assert!(parse(v.to_string().as_bytes()).is_err());
        v["nodes"].as_array_mut().unwrap().pop();
        assert!(parse(v.to_string().as_bytes()).is_ok());
    }
}
