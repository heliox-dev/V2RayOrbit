use super::config::{Config, Profile};
use super::policy::{Budget, Reason, ResultKind, Round, Sample, decide};
use Reason::*;

#[path = "../tests/luci/reports.rs"]
mod reports;

fn round(a: &str, b: &str) -> Round {
    let sample = |v: u8| Sample {
        elapsed_ms: 100,
        result: match v {
            b'+' => ResultKind::Verified,
            b'-' => ResultKind::Transport,
            b'?' => ResultKind::Unknown,
            _ => panic!(),
        },
    };
    Round {
        pairs: std::array::from_fn(|i| Some([sample(a.as_bytes()[i]), sample(b.as_bytes()[i])])),
    }
}

fn replay(a: &str, b: &str) -> Reason {
    decide(&[round(a, b), round(a, b)], None)
}

#[test]
fn requires_two_rounds() {
    assert_eq!(decide(&[round("---", "+++")], None), Inconclusive);
    assert_eq!(decide(&[], None), Inconclusive)
}
#[test]
fn failure() {
    assert_eq!(replay("---", "+++"), Confirmed)
}
#[test]
fn shared_target() {
    assert_eq!(replay("-++", "-++"), Inconclusive)
}
#[test]
fn one_path_failure() {
    assert_eq!(replay("-++", "+++"), Inconclusive)
}
#[test]
fn shared_outage() {
    assert_eq!(replay("---", "---"), SharedFailure)
}
#[test]
fn unpaired() {
    assert_eq!(replay("--+", "-++"), Inconclusive)
}
#[test]
fn two_matching() {
    assert_eq!(replay("--+", "++-"), Confirmed)
}
#[test]
fn unknown_does_not_vote() {
    assert_eq!(replay("-??", "+++"), Inconclusive)
}
#[test]
fn early_majority() {
    assert_eq!(replay("--?", "++?"), Confirmed)
}
#[test]
fn recovery_breaks_streak() {
    assert_eq!(
        decide(&[round("+++", "+++"), round("---", "+++")], None),
        Inconclusive
    )
}
macro_rules! veto {
    ($name:ident,$reason:ident) => {
        #[test]
        fn $name() {
            assert_eq!(
                decide(&[round("---", "+++"), round("---", "+++")], Some($reason)),
                $reason
            )
        }
    };
}
veto!(no_wan, WanDown);
veto!(stale, Stale);
veto!(generation, NetworkChanged);
veto!(not_allowed, RouteMismatch);
veto!(manual, ManualLock);
veto!(budget, BudgetExhausted);
veto!(missing_api, RouteUnknown);
veto!(override_lock, OverridePresent);

#[test]
fn exhaust_all_paired_outcomes() {
    let alphabet = *b"+-?";
    for mut k in 0..729 {
        let v: [u8; 6] = std::array::from_fn(|_| {
            let x = alphabet[k % 3];
            k /= 3;
            x
        });
        let a = std::str::from_utf8(&v[..3]).unwrap();
        let b = std::str::from_utf8(&v[3..]).unwrap();
        let yes = (0..3)
            .filter(|i| v[*i] == b'-' && v[*i + 3] == b'+')
            .count();
        assert_eq!(replay(a, b) == Confirmed, yes >= 2, "{a} {b}");
    }
}
#[test]
fn request_budget_is_atomic() {
    let mut b = Budget { used: 0, limit: 3 };
    assert!(b.take(2));
    assert!(!b.take(2));
    assert_eq!(b.used, 2);
    assert!(b.take(1));
    assert!(!b.take(1))
}
fn example() -> Config {
    serde_json::from_str(include_str!("../examples/monitor.json")).unwrap()
}
#[test]
fn profiles() {
    assert_eq!(Profile::Eco.intervals(), (90, 300));
    assert_eq!(example().profile.intervals(), (30, 120));
    assert_eq!(Profile::Fast.intervals(), (10, 60))
}
#[test]
fn example_valid() {
    example().validate().unwrap()
}
#[test]
fn endpoints_are_distinct_https() {
    for target in [
        "http://one.test/",
        "https://B.example.test./ok",
        "https://no:pass@one.test/",
        "https://127.0.0.1/",
        "https://one.test/a?token=x",
        "https://one.test/#a",
    ] {
        let mut cfg = example();
        cfg.targets[0] = target.into();
        assert!(cfg.validate().is_err(), "{target}")
    }
}
#[test]
fn ports_cannot_overlap() {
    let mut cfg = example();
    cfg.spare.socks_port = cfg.active.socks_port;
    assert!(cfg.validate().is_err());
    let mut cfg = example();
    cfg.api_port = Some(cfg.active.socks_port);
    assert!(cfg.validate().is_err())
}
#[test]
fn tags_must_be_distinct() {
    let mut cfg = example();
    cfg.active.outbound = cfg.spare.outbound.clone();
    assert!(cfg.validate().is_err());
    let mut cfg = example();
    cfg.active_inbound = Some(cfg.spare.inbound.clone());
    assert!(cfg.validate().is_err())
}
#[test]
fn rejects_unbounded_settings() {
    let mut cfg = example();
    cfg.timeout_ms = u64::MAX;
    assert!(cfg.validate().is_err());
    let mut cfg = example();
    cfg.request_limit = u32::MAX;
    assert!(cfg.validate().is_err())
}
#[test]
fn missing_pairs_never_vote() {
    assert!(!Round::default().confirmed());
    assert!(!Round::default().all_failed())
}
