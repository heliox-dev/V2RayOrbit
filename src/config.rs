use reqwest::Url;
use serde::Deserialize;
use std::io::{self, Read};

pub const CONFIG_BYTES: usize = 64 * 1024;

pub fn read_bounded(path: &std::path::Path, max: usize) -> io::Result<Vec<u8>> {
    let file = std::fs::File::open(path)?;
    let size = file.metadata()?.len();
    if size > max as u64 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::with_capacity(size as usize);
    file.take(max as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > max {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}
use std::path::PathBuf;

#[derive(Clone, Copy, Deserialize, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Profile {
    Eco,
    #[default]
    Balanced,
    Fast,
}
impl Profile {
    pub fn intervals(self) -> (u64, u64) {
        match self {
            Self::Eco => (90, 300),
            Self::Balanced => (30, 120),
            Self::Fast => (10, 60),
        }
    }
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Path {
    pub inbound: String,
    pub outbound: String,
    pub socks_port: u16,
}
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub active: Path,
    pub spare: Path,
    pub targets: [String; 3],
    pub api_port: Option<u16>,
    pub active_inbound: Option<String>,
    pub balancer: Option<String>,
    pub ca_file: Option<PathBuf>,
    pub wan_file: Option<PathBuf>,
    #[serde(default)]
    pub profile: Profile,
    #[serde(default)]
    pub manual_lock: bool,
    #[serde(default = "budget")]
    pub request_limit: u32,
    #[serde(default = "timeout")]
    pub timeout_ms: u64,
}
fn budget() -> u32 {
    5000
}
fn timeout() -> u64 {
    2000
}

fn tag(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
}

impl Config {
    pub fn parse(data: &[u8]) -> Result<Self, String> {
        let cfg: Self = serde_json::from_slice(data).map_err(|e| {
            format!(
                "invalid config near line {}, column {}",
                e.line(),
                e.column()
            )
        })?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        let (a, b) = (&self.active, &self.spare);
        if a.socks_port == 0
            || b.socks_port == 0
            || a.socks_port == b.socks_port
            || self
                .api_port
                .is_some_and(|p| [0, a.socks_port, b.socks_port].contains(&p))
        {
            return Err("use distinct nonzero loopback ports");
        }
        if a.inbound == b.inbound
            || a.outbound == b.outbound
            || [&a.inbound, &b.inbound, &a.outbound, &b.outbound]
                .iter()
                .any(|s| !tag(s))
            || self
                .active_inbound
                .as_ref()
                .is_some_and(|v| !tag(v) || v == &a.inbound || v == &b.inbound)
            || self.balancer.as_ref().is_some_and(|v| !tag(v))
        {
            return Err("invalid or duplicate path tags");
        }
        if !(250..=10000).contains(&self.timeout_ms) || self.request_limit > 100_000 {
            return Err("timeout_ms must be 250..10000 and request_limit at most 100000");
        }
        let mut hosts = Vec::with_capacity(self.targets.len());
        for t in &self.targets {
            let url = Url::parse(t).map_err(|_| "invalid target URL")?;
            let host = url.domain().ok_or("targets must have DNS names")?;
            // URL parsing normalizes case and IDNA but accepts empty DNS labels.
            let name = host.strip_suffix('.').unwrap_or(host);
            if name.len() > 253
                || name.split('.').any(|label| {
                    label.is_empty()
                        || label.len() > 63
                        || label.starts_with('-')
                        || label.ends_with('-')
                        || !label
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || c == b'-')
                })
            {
                return Err("invalid target hostname");
            }
            if url.scheme() != "https"
                || !url.username().is_empty()
                || url.password().is_some()
                || url.fragment().is_some()
                || url.query().is_some()
                || url.port() == Some(0)
                || hosts.iter().any(|h: &String| h == name)
            {
                return Err(
                    "use three distinct HTTPS hosts without credentials, queries or fragments",
                );
            }
            hosts.push(name.to_owned());
        }
        Ok(())
    }
}
