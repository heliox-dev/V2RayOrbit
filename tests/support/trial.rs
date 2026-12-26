//! The only Xray writer. Compiled exclusively into the integration test.
use super::{HOST, NAMES, Responder};
use prost::Message;
use reqwest::{Certificate, Client, Proxy, redirect::Policy};
use serde_json::Value;
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};
use tonic::{client::Grpc, codegen::http::uri::PathAndQuery, transport::Channel};
use v2rayorbit::failover::{Control, Guard, Outcome, Trial};

#[derive(Clone, Message)]
struct Override {
    #[prost(string, tag = "1")]
    tag: String,
    #[prost(string, tag = "2")]
    target: String,
}
#[derive(Clone, Message)]
struct Info {
    #[prost(message, optional, tag = "1")]
    balancer: Option<Balancer>,
}
#[derive(Clone, Message)]
struct Balancer {
    #[prost(message, optional, tag = "5")]
    selected: Option<Target>,
}
#[derive(Clone, Message)]
struct Target {
    #[prost(string, tag = "2")]
    target: String,
}
#[derive(Clone, Message)]
struct Empty {}

struct Lab<'a> {
    channel: Channel,
    client: Client,
    root: &'a Path,
    config: Vec<u8>,
}
impl Lab<'_> {
    async fn call<T: Message + Default + Send + Sync + 'static>(
        &self,
        path: &'static str,
        target: &str,
    ) -> Option<T> {
        let mut client = Grpc::new(self.channel.clone());
        // The empty target is omitted on the wire, leaving just the balancer tag for reads.
        let msg = Override {
            tag: "lab".into(),
            target: target.into(),
        };
        tokio::time::timeout(Duration::from_secs(2), async {
            client.ready().await.ok()?;
            client
                .unary(
                    tonic::Request::new(msg),
                    PathAndQuery::from_static(path),
                    tonic_prost::ProstCodec::default(),
                )
                .await
                .ok()
                .map(tonic::Response::into_inner)
        })
        .await
        .ok()
        .flatten()
    }
    async fn status(&self) -> Option<u16> {
        let url = format!("https://{}/ready", NAMES[0]);
        Some(self.client.get(url).send().await.ok()?.status().as_u16())
    }
}
impl Guard for Lab<'_> {
    fn unchanged(&self, generation: &str) -> bool {
        fs::read(self.root.join("monitor.json")).ok().as_ref() == Some(&self.config)
            && fs::read_to_string(self.root.join("wan")).ok().as_deref() == Some(generation)
    }
}
impl Control for Lab<'_> {
    async fn selection(&mut self) -> Option<String> {
        let info: Info = self
            .call(
                "/xray.app.router.command.RoutingService/GetBalancerInfo",
                "",
            )
            .await?;
        Some(info.balancer?.selected?.target)
    }
    async fn select(&mut self, target: &str) -> bool {
        self.call::<Empty>(
            "/xray.app.router.command.RoutingService/OverrideBalancerTarget",
            target,
        )
        .await
        .is_some()
    }
    async fn verify(&mut self) -> bool {
        self.status().await == Some(204)
    }
}

pub fn exercise(
    root: &Path,
    api: u16,
    current: u16,
    a: &Responder,
    b: &Responder,
    confirm: impl Fn() -> Value,
    select: impl Fn(&str),
) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let channel = tonic::transport::Endpoint::from_shared(format!("http://{HOST}:{api}"))
            .unwrap()
            .connect_timeout(Duration::from_secs(2))
            .connect()
            .await
            .unwrap();
        let pem = fs::read(root.join("ca.pem")).unwrap();
        let client = Client::builder()
            .no_proxy()
            .proxy(Proxy::all(format!("socks5h://{HOST}:{current}")).unwrap())
            .tls_built_in_root_certs(false)
            .add_root_certificate(Certificate::from_pem(&pem).unwrap())
            .pool_max_idle_per_host(0)
            .redirect(Policy::none())
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(2))
            .build()
            .unwrap();
        a.set([503; 3]);
        for expected in [
            Outcome::VerifiedAndRestored,
            Outcome::FailedAndRestored,
            Outcome::Blocked,
        ] {
            b.set([204; 3]);
            let generation = fs::read_to_string(root.join("wan")).unwrap();
            let issued = Instant::now();
            let report = confirm();
            assert_eq!(report["reason"], "confirmed");
            let trial = Trial::confirmed(
                "node-b",
                report["proposal"].as_str(),
                &generation,
                issued,
                Duration::from_secs(report["valid_for_s"].as_u64().unwrap()),
            )
            .unwrap();
            let config = fs::read(root.join("monitor.json")).unwrap();
            let mut lab = Lab {
                channel: channel.clone(),
                client: client.clone(),
                root,
                config,
            };
            assert_eq!(lab.selection().await.as_deref(), Some(""));
            assert_eq!(lab.status().await, Some(503));
            if expected == Outcome::FailedAndRestored {
                // The spare starts redirecting after the monitor confirmed it.
                b.set([302; 3]);
            }
            if expected == Outcome::Blocked {
                select("node-a");
            }
            let before = (a.hits().len(), b.hits().len());
            assert_eq!(trial.run(&mut lab).await, expected);
            if expected == Outcome::Blocked {
                assert_eq!(lab.selection().await.as_deref(), Some("node-a"));
                select("-r");
                assert_eq!(b.hits().len(), before.1);
            } else {
                assert_eq!(b.hits().len(), before.1 + 1);
            }
            assert_eq!(lab.selection().await.as_deref(), Some(""));
            assert_eq!(lab.status().await, Some(503));
            assert_eq!(a.hits().len(), before.0 + 1);
            println!("passed phase 2 {expected:?}");
        }
    });
}
