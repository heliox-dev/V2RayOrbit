//! Disposable Xray RPCs. Compiled exclusively into the integration test.
use super::{Core, HOST, MONITOR, NAMES, Process, Responder, SLOW};
use prost::Message;
use reqwest::{Certificate, Client, Proxy, redirect::Policy};
use serde_json::{Value, json};
use std::{
    fs,
    process::Command,
    time::{Duration, Instant},
};
use tokio::sync::Notify;
use tonic::{
    client::Grpc,
    codegen::http::uri::PathAndQuery,
    transport::{Channel, Endpoint},
};
use v2rayorbit::failover::{Control, Inputs, Outcome, Session, Trial};

const RPC_TIMEOUT: Duration = Duration::from_secs(2);
const HTTP_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Clone, Message)]
struct GetBalancerInfoRequest {
    #[prost(string, tag = "1")]
    tag: String,
}
#[derive(Clone, Message)]
struct OverrideBalancerTargetRequest {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Boundary {
    BeforeSwitch,
    AfterSwitch,
    BeforeVerify,
    AfterVerify,
    BeforeReset,
    AfterReset,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    Healthy,
    Redirect,
    Manual,
    Lock,
    Tag,
    MissingConfig,
    Reconnect,
    MissingWan,
    Expired,
    MissingRead(usize),
    LostAck,
    Timeout,
    Takeover,
    ResetFailure,
    ReconnectAfterWrite,
    ReconnectDuringVerify,
    LockAfterWrite,
    Restart,
    RestartAfterWrite,
    Cancel(Boundary),
}

struct Lab<'a, 'b> {
    core: &'a mut Core<'b>,
    channel: Channel,
    client: Client,
    spare: &'a Responder,
    case: Case,
    clock: Option<Instant>,
    writes: Vec<String>,
    reads: usize,
    cancelled: &'a Notify,
}

pub(super) async fn connect(api: u16) -> Channel {
    Endpoint::from_shared(format!("http://{HOST}:{api}"))
        .unwrap()
        .connect_timeout(RPC_TIMEOUT)
        .connect()
        .await
        .unwrap()
}

impl Core<'_> {
    async fn call<I, O>(&mut self, channel: &Channel, path: &'static str, msg: I) -> Option<O>
    where
        I: Message + Send + Sync + 'static,
        O: Message + Default + Send + Sync + 'static,
    {
        let mut client = Grpc::new(channel.clone());
        tokio::time::timeout(RPC_TIMEOUT, async {
            client.ready().await.ok()?;
            if !self.alive() {
                return None;
            }
            let mut request = tonic::Request::new(msg);
            request.set_timeout(RPC_TIMEOUT);
            client
                .unary(
                    request,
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

    pub(super) async fn read_tag(&mut self, channel: &Channel) -> Option<String> {
        let info: Info = self
            .call(
                channel,
                "/xray.app.router.command.RoutingService/GetBalancerInfo",
                GetBalancerInfoRequest {
                    tag: self.group.into(),
                },
            )
            .await?;
        Some(info.balancer?.selected?.target)
    }

    pub(super) async fn write_tag(&mut self, channel: &Channel, target: &str) -> bool {
        self.call::<_, Empty>(
            channel,
            "/xray.app.router.command.RoutingService/OverrideBalancerTarget",
            OverrideBalancerTargetRequest {
                tag: self.group.into(),
                target: target.into(),
            },
        )
        .await
        .is_some()
    }
}

impl Lab<'_, '_> {
    async fn readback(&mut self) -> Option<String> {
        let tag = self.core.read_tag(&self.channel).await?;
        assert_eq!(tag, self.core.selection(), "CLI and RPC disagree");
        Some(tag)
    }

    async fn status(client: &Client) -> reqwest::Result<u16> {
        let url = format!("https://{}/ready", NAMES[0]);
        Ok(client.get(url).send().await?.status().as_u16())
    }

    async fn boundary(&self, point: Boundary) {
        if self.case == Case::Cancel(point) {
            self.cancelled.notify_one();
            std::future::pending::<()>().await;
        }
    }

    async fn restart(&mut self) {
        self.core.restart();
        self.channel = connect(self.core.api).await;
    }

    fn edit(&self, case: Case) {
        let path = self.core.root.join("monitor.json");
        let wan = self.core.root.join("wan");
        match case {
            Case::Lock | Case::LockAfterWrite | Case::Tag => {
                let mut data: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                if case == Case::Tag {
                    data["spare"]["outbound"] = json!("edited");
                } else {
                    data["manual_lock"] = json!(true);
                }
                fs::write(path, data.to_string()).unwrap();
            }
            Case::MissingConfig => fs::remove_file(path).unwrap(),
            Case::Reconnect | Case::ReconnectAfterWrite | Case::ReconnectDuringVerify => {
                fs::write(wan, "up 3").unwrap()
            }
            Case::MissingWan => fs::remove_file(wan).unwrap(),
            _ => unreachable!(),
        }
    }

    fn prepare(&mut self, cfg: &Value) -> Inputs {
        let root = self.core.root;
        let path = root.join("monitor.json");
        fs::write(&path, cfg.to_string()).unwrap();
        fs::write(root.join("wan"), "up 2").unwrap();
        let config = fs::read(&path).unwrap();
        let data: Value = serde_json::from_slice(&config).unwrap();
        assert_eq!(data["manual_lock"], false);
        assert!(data["wan_file"] == json!(root.join("wan")));
        let inputs = Inputs {
            config,
            generation: fs::read_to_string(root.join("wan")).unwrap(),
            active: data["active"]["outbound"].as_str().unwrap().into(),
            spare: data["spare"]["outbound"].as_str().unwrap().into(),
            balancer: data["balancer"].as_str().unwrap().into(),
            instance: self.core.instance,
            started: Instant::now(),
        };
        assert!(self.owns(&inputs) && self.unchanged(&inputs));
        inputs
    }

    fn confirm(&mut self, inputs: Inputs) -> Trial {
        let path = self.core.root.join("monitor.json");
        // Only the stdout of this one child can authorize a trial.
        let output = Process::capture(Command::new(MONITOR).arg("once").arg(path));
        let report: Value = serde_json::from_str(&output).unwrap();
        let ttl = Duration::from_secs(report["valid_for_s"].as_u64().unwrap());
        let started = inputs.started;
        let trial = inputs
            .confirmed(
                report["reason"].as_str().unwrap(),
                report["proposal"].as_str(),
                ttl,
                self.now(),
            )
            .expect("expected a fresh confirmed spare");
        if self.case == Case::Expired {
            self.clock = Some(started + ttl);
        }
        trial
    }
}

impl Control for Lab<'_, '_> {
    fn now(&self) -> Instant {
        self.clock.unwrap_or_else(Instant::now)
    }

    fn owns(&mut self, i: &Inputs) -> bool {
        i.balancer == self.core.group && self.core.instance == i.instance && self.core.alive()
    }

    fn unchanged(&self, i: &Inputs) -> bool {
        i.active == "node-a"
            && i.spare == "node-b"
            && fs::read(self.core.root.join("monitor.json")).ok().as_ref() == Some(&i.config)
            && fs::read_to_string(self.core.root.join("wan")).ok().as_ref() == Some(&i.generation)
    }

    async fn selection(&mut self) -> Option<String> {
        self.reads += 1;
        let tag = self.readback().await?;
        (self.case != Case::MissingRead(self.reads)).then_some(tag)
    }

    async fn select(&mut self, target: &str) -> bool {
        use Boundary::*;
        let reset = target.is_empty();
        self.boundary(if reset { BeforeReset } else { BeforeSwitch })
            .await;
        if reset && self.case == Case::ResetFailure {
            return false; // reject the reset locally before dispatch
        }
        self.writes.push(target.into());
        if !self.core.write_tag(&self.channel, target).await {
            return false;
        }
        self.boundary(if reset { AfterReset } else { AfterSwitch })
            .await;
        if !reset {
            match self.case {
                Case::LostAck => return false,
                Case::ReconnectAfterWrite | Case::LockAfterWrite => self.edit(self.case),
                Case::RestartAfterWrite => self.restart().await,
                _ => {}
            }
        }
        true
    }

    async fn verify(&mut self, trial: &Trial) -> bool {
        self.boundary(Boundary::BeforeVerify).await;
        let before = self.spare.hits().len();
        let request = Self::status(&self.client);
        tokio::pin!(request);
        let status = loop {
            tokio::select! {
                result = &mut request => break result,
                () = tokio::time::sleep(Duration::from_millis(20)) => {
                    // A slow responder keeps the connection open until the
                    // fixture changes the live input or native selection.
                    if self.spare.hits().len() > before {
                        match self.case {
                            Case::Takeover => {
                                self.core.select("node-a");
                                return false;
                            }
                            Case::ReconnectDuringVerify => self.edit(self.case),
                            _ => {}
                        }
                    }
                    if !self.core.alive() || !trial.valid(self) {
                        return false;
                    }
                }
            }
        };
        self.boundary(Boundary::AfterVerify).await;
        match self.case {
            Case::Takeover | Case::ReconnectDuringVerify => panic!("missed in-flight fault"),
            Case::Timeout => assert!(status.as_ref().is_err_and(reqwest::Error::is_timeout)),
            Case::Redirect => assert_eq!(status.as_ref().ok(), Some(&302)),
            _ => {}
        }
        matches!(status, Ok(204))
    }
}

pub fn exercise(core: &mut Core, current: u16, a: &Responder, b: &Responder, cfg: &Value) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let pem = fs::read(core.root.join("ca.pem")).unwrap();
        let client = Client::builder()
            .no_proxy()
            .proxy(Proxy::all(format!("socks5h://{HOST}:{current}")).unwrap())
            .tls_built_in_root_certs(false)
            .add_root_certificate(Certificate::from_pem(&pem).unwrap())
            .pool_max_idle_per_host(0)
            .redirect(Policy::none())
            .retry(reqwest::retry::never())
            .timeout(HTTP_TIMEOUT)
            .build().unwrap();
        let cancelled = Notify::new();
        let mut session = Session::new(Lab {
            channel: connect(core.api).await, core, client, spare: b, case: Case::Healthy,
            clock: None, writes: vec![], reads: 0, cancelled: &cancelled,
        });
        a.set([503; 3]);
        use Boundary::*;
        use Case::*;
        use Outcome::*;
        // Case, outcome, dispatched writes, new spare hits, native selection.
        for (case, expected, writes, hits, selected) in [
            (Healthy, Some(VerifiedAndRestored), 2, 1, ""),
            (Redirect, Some(FailedAndRestored), 2, 1, ""),
            (Manual, Some(Blocked), 0, 0, "node-a"),
            (Lock, Some(Blocked), 0, 0, ""),
            (Tag, Some(Blocked), 0, 0, ""),
            (MissingConfig, Some(Blocked), 0, 0, ""),
            (Reconnect, Some(Blocked), 0, 0, ""),
            (MissingWan, Some(Blocked), 0, 0, ""),
            (Expired, Some(Blocked), 0, 0, ""),
            (MissingRead(1), Some(StateUnknown), 0, 0, ""),
            (LostAck, Some(FailedAndRestored), 2, 0, ""),
            (Timeout, Some(FailedAndRestored), 2, 1, ""),
            (Takeover, Some(SelectionChanged), 1, 1, "node-a"),
            (ResetFailure, Some(StateUnknown), 1, 1, "node-b"),
            (MissingRead(2), Some(StateUnknown), 1, 0, "node-b"),
            (MissingRead(3), Some(StateUnknown), 1, 1, "node-b"),
            (MissingRead(4), Some(StateUnknown), 2, 1, ""),
            (ReconnectAfterWrite, Some(FailedAndRestored), 2, 0, ""),
            (ReconnectDuringVerify, Some(FailedAndRestored), 2, 1, ""),
            (LockAfterWrite, Some(FailedAndRestored), 2, 0, ""),
            (Restart, Some(StateUnknown), 0, 0, ""),
            (RestartAfterWrite, Some(StateUnknown), 1, 0, ""),
            (Cancel(BeforeSwitch), None, 0, 0, ""),
            (Cancel(AfterSwitch), None, 1, 0, "node-b"),
            (Cancel(BeforeVerify), None, 1, 0, "node-b"),
            (Cancel(AfterVerify), None, 1, 1, "node-b"),
            (Cancel(BeforeReset), None, 1, 1, "node-b"),
            (Cancel(AfterReset), None, 2, 1, ""),
        ] {
            let lab = session.control_mut();
            lab.case = case;
            lab.clock = None;
            lab.reads = 0;
            lab.writes.clear();
            b.set([204; 3]);
            assert_eq!(lab.readback().await.as_deref(), Some(""));
            assert_eq!(Lab::status(&lab.client).await.unwrap(), 503);
            let inputs = lab.prepare(cfg);
            let trial = lab.confirm(inputs);
            let before = (a.hits().len(), b.hits().len());
            // Deterministic hook between monitor completion and trial entry.
            match case {
                Manual => lab.core.select("node-a"),
                Redirect => b.set([302; 3]),
                Timeout | Takeover | ReconnectDuringVerify => b.set([SLOW; 3]),
                Lock | Tag | MissingConfig | Reconnect | MissingWan => lab.edit(case),
                Restart => lab.restart().await,
                _ => {}
            }
            let result = tokio::select! {
                outcome = session.run(trial) => Some(outcome),
                () = cancelled.notified() => None,
            };
            assert_eq!(result, expected, "{case:?}");
            assert_eq!(session.suspended(), matches!(result, None | Some(StateUnknown | SelectionChanged)));
            let lab = session.control_mut();
            assert_eq!(lab.writes, ["node-b", ""][..writes], "{case:?}");
            assert_eq!(lab.readback().await.as_deref(), Some(selected), "{case:?}");
            assert_eq!(a.hits().len(), before.0, "{case:?}");
            assert_eq!(b.hits().len(), before.1 + hits, "{case:?}");

            // Only the fixture operator may clear a surviving selection.
            if !selected.is_empty() {
                lab.core.select("-r");
            }
            lab.case = Healthy;
            assert!(session.reconcile().await);
            assert_eq!(Lab::status(&session.control_mut().client).await.unwrap(), 503);
            assert_eq!(a.hits().len(), before.0 + 1);
            assert_eq!(b.hits().len(), before.1 + hits);
            println!("passed phase 2 {case:?} {result:?} writes={writes} spare_hits={hits} selected={selected:?}");
        }
    });
}
