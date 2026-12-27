//! Keep browser fixtures in sync with the CLI serializer.
use super::*;
use crate::{
    monitor::{Monitor, Report},
    xray::Hint,
};

#[tokio::test]
async fn metadata_matches_the_configured_budget_and_lock() {
    let mut cfg = example();
    cfg.manual_lock = true;
    cfg.request_limit = 0;
    let r = Monitor::new(&cfg).unwrap().cycle(&cfg).await;
    assert_eq!(r.schema_version, 1);
    assert!(r.manual_lock);
    assert_eq!(r.reason, BudgetExhausted);
    assert_eq!(r.requests_remaining, 0);
}

#[test]
fn public_status_fixtures() {
    use ResultKind::*;
    let ok = Sample {
        result: Verified,
        elapsed_ms: 83,
    };
    let fail = Sample {
        result: UnexpectedStatus,
        elapsed_ms: 112,
    };
    let timeout = Sample {
        result: Timeout,
        elapsed_ms: 2000,
    };
    let reports: Vec<_> = [
        Healthy,
        ManualLock,
        WanDown,
        NetworkChanged,
        Stale,
        BudgetExhausted,
        RouteUnknown,
        RouteMismatch,
        OverridePresent,
        Inconclusive,
        SharedFailure,
        Confirmed,
    ]
    .into_iter()
    .map(|reason| {
        let missing = matches!(reason, WanDown | NetworkChanged | BudgetExhausted);
        let rounds = match reason {
            Confirmed => vec![
                Round {
                    pairs: [Some([fail, ok]), Some([timeout, ok]), None],
                },
                Round {
                    pairs: [Some([fail, ok]), Some([ok, ok]), Some([fail, ok])],
                },
            ],
            Inconclusive => vec![Round {
                pairs: [Some([ok, ok]), Some([timeout, ok]), Some([fail, fail])],
            }],
            SharedFailure => vec![Round {
                pairs: [Some([fail, timeout]); 3],
            }],
            _ => vec![],
        };
        let used = match reason {
            Confirmed => 12,
            SharedFailure | Inconclusive => 8,
            WanDown | NetworkChanged | BudgetExhausted => 0,
            _ => 2,
        };
        Report {
            schema_version: 1,
            manual_lock: reason == ManualLock,
            duration_ms: if reason == Confirmed { 3458 } else { 115 },
            requests_remaining: if reason == BudgetExhausted {
                0
            } else {
                5000 - used
            },
            timestamp_unix: 1798368000,
            sequence: 42,
            target_index: 0,
            spare_target_index: (!missing).then_some(0),
            active: (!missing).then_some(if reason == Healthy { ok } else { fail }),
            spare: (!missing).then_some(if reason == SharedFailure { timeout } else { ok }),
            rounds,
            hints: (reason == Healthy).then_some([
                Some(Hint {
                    alive: false,
                    delay_ms: 10,
                    last_try_unix: 1798367999,
                }),
                None,
            ]),
            requests_used: used,
            reason,
            proposal: (reason == Confirmed).then(|| "private-test-tag".into()),
            valid_for_s: if reason == Confirmed { 10 } else { 0 },
        }
    })
    .collect();
    let mut data = String::new();
    for report in reports {
        data.push_str(&serde_json::to_string(&report).unwrap());
        data.push('\n');
    }
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/luci/reports.jsonl");
    if std::env::var_os("ORBIT_UPDATE_FIXTURES").is_some() {
        std::fs::write(&file, &data).unwrap();
    }
    assert_eq!(std::fs::read_to_string(file).unwrap(), data);
}
