//! The small read-only subset of Xray's routing and observatory wire contracts.
//! No handler, mutation or subscription RPCs are included.
use crate::{config::Config, policy::Reason};
use prost::Message;
use serde::Serialize;
use std::time::Duration;
use tonic::{
    client::Grpc,
    codegen::http::uri::PathAndQuery,
    transport::{Channel, Endpoint},
};

#[derive(Clone, Message)]
struct Context {
    #[prost(string, tag = "1")]
    inbound: String,
    #[prost(int32, tag = "2")]
    network: i32,
    #[prost(uint32, tag = "6")]
    port: u32,
    #[prost(string, tag = "7")]
    domain: String,
    #[prost(string, repeated, tag = "11")]
    groups: Vec<String>,
    #[prost(string, tag = "12")]
    outbound: String,
}
#[derive(Clone, Message)]
struct RouteRequest {
    #[prost(message, optional, tag = "1")]
    context: Option<Context>,
    #[prost(string, repeated, tag = "2")]
    fields: Vec<String>,
}
#[derive(Clone, Message)]
struct Tag {
    #[prost(string, tag = "1")]
    value: String,
}
#[derive(Clone, Message)]
struct OverrideInfo {
    // Both supported Xray versions encode OverrideInfo.target as field 2.
    // Field 1 belongs to the GetBalancerInfoRequest tag instead.
    #[prost(string, tag = "2")]
    target: String,
}
#[derive(Clone, Message)]
struct Balancer {
    #[prost(message, optional, tag = "5")]
    selected: Option<OverrideInfo>,
}
#[derive(Clone, Message)]
struct Info {
    #[prost(message, optional, tag = "1")]
    balancer: Option<Balancer>,
}
#[derive(Clone, Message)]
struct Empty {}
#[derive(Clone, Message)]
struct Observations {
    #[prost(message, optional, tag = "1")]
    status: Option<Statuses>,
}
#[derive(Clone, Message)]
struct Statuses {
    #[prost(message, repeated, tag = "1")]
    items: Vec<Status>,
}
#[derive(Clone, Message)]
struct Status {
    #[prost(bool, tag = "1")]
    alive: bool,
    #[prost(int64, tag = "2")]
    delay: i64,
    #[prost(string, tag = "4")]
    tag: String,
    #[prost(int64, tag = "6")]
    last_try: i64,
}

#[derive(Serialize, Debug)]
pub struct Hint {
    pub alive: bool,
    pub delay_ms: i64,
    pub last_try_unix: i64,
}
pub type Hints = [Option<Hint>; 2];

async fn connect(port: u16) -> Result<Channel, Reason> {
    Endpoint::from_shared(format!("http://127.0.0.1:{port}"))
        .map_err(|_| Reason::RouteUnknown)?
        .connect_timeout(Duration::from_millis(600))
        .connect()
        .await
        .map_err(|_| Reason::RouteUnknown)
}
async fn read<I, O>(ch: &Channel, path: &'static str, request: I) -> Result<O, Reason>
where
    I: Message + Send + Sync + 'static,
    O: Message + Default + Send + Sync + 'static,
{
    let mut client = Grpc::new(ch.clone()).max_decoding_message_size(256 * 1024);
    client.ready().await.map_err(|_| Reason::RouteUnknown)?;
    let result = client
        .unary(
            tonic::Request::new(request),
            PathAndQuery::from_static(path),
            tonic_prost::ProstCodec::default(),
        )
        .await
        .map_err(|_| Reason::RouteUnknown)?;
    Ok(result.into_inner())
}

pub async fn hints(cfg: &Config) -> Option<Hints> {
    let port = cfg.api_port?;
    tokio::time::timeout(Duration::from_millis(800), async {
        let ch = connect(port).await.ok()?;
        let obs: Observations = read(
            &ch,
            "/xray.core.app.observatory.command.ObservatoryService/GetOutboundStatus",
            Empty {},
        )
        .await
        .ok()?;
        let rows = obs.status?.items;
        Some([&cfg.active, &cfg.spare].map(|p| {
            rows.iter().find(|r| r.tag == p.outbound).map(|r| Hint {
                alive: r.alive,
                delay_ms: r.delay,
                last_try_unix: r.last_try,
            })
        }))
    })
    .await
    .ok()
    .flatten()
}

async fn inspect(cfg: &Config) -> Result<(), Reason> {
    let current = cfg.active_inbound.as_ref().ok_or(Reason::RouteUnknown)?;
    let ch = connect(cfg.api_port.ok_or(Reason::RouteUnknown)?).await?;
    if let Some(tag) = &cfg.balancer {
        let msg: Info = read(
            &ch,
            "/xray.app.router.command.RoutingService/GetBalancerInfo",
            Tag { value: tag.clone() },
        )
        .await?;
        let active = msg.balancer.ok_or(Reason::RouteUnknown)?.selected;
        if active.is_some_and(|s| !s.target.is_empty()) {
            return Err(Reason::OverridePresent);
        }
    }
    for target in &cfg.targets {
        let url = reqwest::Url::parse(target).map_err(|_| Reason::RouteUnknown)?;
        for (inbound, outbound) in [
            (&cfg.active.inbound, &cfg.active.outbound),
            (&cfg.spare.inbound, &cfg.spare.outbound),
            (current, &cfg.active.outbound),
        ] {
            let context = Context {
                inbound: inbound.clone(),
                domain: url.domain().ok_or(Reason::RouteUnknown)?.into(),
                port: u32::from(url.port_or_known_default().unwrap_or(443)),
                network: 2,
                ..Default::default()
            };
            let response: Context = read(
                &ch,
                "/xray.app.router.command.RoutingService/TestRoute",
                RouteRequest {
                    context: Some(context),
                    fields: vec!["outbound".into()],
                },
            )
            .await?;
            if response.outbound != *outbound || !response.groups.is_empty() {
                return Err(Reason::RouteMismatch);
            }
        }
    }
    Ok(())
}

pub async fn verify(cfg: &Config) -> Result<(), Reason> {
    tokio::time::timeout(Duration::from_secs(2), inspect(cfg))
        .await
        .unwrap_or(Err(Reason::RouteUnknown))
}
