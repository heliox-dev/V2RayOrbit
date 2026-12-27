use crate::{
    config::Config,
    policy::{ResultKind, Sample},
};
use reqwest::{Certificate, Client, Proxy, redirect::Policy};
use std::time::{Duration, Instant};

pub struct Probes {
    clients: [Client; 2],
}
impl Probes {
    pub fn new(cfg: &Config) -> Result<Self, &'static str> {
        // Both probes must use the same trust snapshot even during a CA rotation.
        let ca = cfg
            .ca_file
            .as_ref()
            .map(|path| {
                let pem =
                    crate::config::read_bounded(path, 512 * 1024).map_err(|_| "cannot read CA")?;
                Certificate::from_pem(&pem).map_err(|_| "invalid CA")
            })
            .transpose()?;
        let client = |port: u16| {
            let proxy =
                Proxy::all(format!("socks5h://127.0.0.1:{port}")).map_err(|_| "invalid proxy")?;
            let mut builder = Client::builder()
                .no_proxy()
                .proxy(proxy)
                .pool_max_idle_per_host(0)
                .redirect(Policy::none())
                .retry(reqwest::retry::never())
                .http1_only()
                .timeout(Duration::from_millis(cfg.timeout_ms));
            if let Some(root) = &ca {
                builder = builder
                    .tls_built_in_root_certs(false)
                    .add_root_certificate(root.clone());
            }
            builder
                .build()
                .map_err(|_| "cannot initialize HTTPS client")
        };
        Ok(Self {
            clients: [
                client(cfg.active.socks_port)?,
                client(cfg.spare.socks_port)?,
            ],
        })
    }
    pub async fn check(&self, which: usize, url: &str) -> Sample {
        let start = Instant::now();
        let result = match self.clients[which].get(url).send().await {
            Ok(response) if response.status().as_u16() == 204 => ResultKind::Verified,
            Ok(_) => ResultKind::UnexpectedStatus,
            Err(e) if e.is_timeout() => ResultKind::Timeout,
            Err(_) => ResultKind::Transport,
        };
        Sample {
            result,
            elapsed_ms: start.elapsed().as_millis() as u64,
        }
    }
}
