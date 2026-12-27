use super::*;
use Outcome::*;
use std::task::{Context, Waker};

const TTL: Duration = Duration::from_secs(10);

fn inputs(started: Instant) -> Inputs {
    Inputs {
        config: vec![1],
        generation: "up 1".into(),
        active: "a".into(),
        spare: "b".into(),
        balancer: "group".into(),
        instance: 1,
        started,
    }
}

fn trial(now: Instant) -> Trial {
    inputs(now)
        .confirmed("confirmed", Some("b"), TTL, now)
        .unwrap()
}

#[test]
fn rejects_empty_or_unconfirmed_inputs() {
    let now = Instant::now();
    for (reason, proposal) in [
        ("stale", Some("b")),
        ("confirmed", None),
        ("confirmed", Some("a")),
        ("confirmed", Some("")),
    ] {
        assert!(inputs(now).confirmed(reason, proposal, TTL, now).is_none());
    }
    for bad in [
        Inputs {
            instance: 0,
            ..inputs(now)
        },
        Inputs {
            config: vec![],
            ..inputs(now)
        },
        Inputs {
            generation: "up  ".into(),
            ..inputs(now)
        },
        Inputs {
            generation: "down".into(),
            ..inputs(now)
        },
        Inputs {
            active: "".into(),
            ..inputs(now)
        },
        Inputs {
            active: "b".into(),
            ..inputs(now)
        },
        Inputs {
            spare: "".into(),
            ..inputs(now)
        },
        Inputs {
            balancer: " ".into(),
            ..inputs(now)
        },
    ] {
        let proposal = bad.spare.clone();
        assert!(
            bad.confirmed("confirmed", Some(&proposal), TTL, now)
                .is_none()
        );
    }
}

#[test]
fn deadline_is_exclusive_and_never_extends_past_ten_seconds() {
    let start = Instant::now();
    let tick = Duration::from_nanos(1);
    let valid = |started, ttl, now| {
        inputs(started)
            .confirmed("confirmed", Some("b"), ttl, now)
            .is_some()
    };
    assert!(valid(start, TTL, start + TTL - tick));
    assert!(!valid(start, TTL, start + TTL));
    assert!(!valid(start, TTL, start + TTL + tick));
    assert!(!valid(start + tick, TTL, start));
    assert!(!valid(start, TTL + tick, start));
    assert!(!valid(start, Duration::ZERO, start));
    assert!(!valid(start, Duration::MAX, start));
}

struct Fake {
    now: Instant,
    selected: String,
    events: Vec<&'static str>,
    missing: Option<usize>,
    expire: Option<usize>,
    restart: Option<usize>,
    cancel: Option<usize>,
    lost_ack: bool,
    takeover: bool,
    reset_failed: bool,
    healthy: bool,
}

impl Fake {
    fn new() -> Self {
        Self {
            now: Instant::now(),
            selected: String::new(),
            events: vec![],
            missing: None,
            expire: None,
            restart: None,
            cancel: None,
            lost_ack: false,
            takeover: false,
            reset_failed: false,
            healthy: true,
        }
    }

    async fn point(&mut self, event: &'static str) {
        self.events.push(event);
        let point = Some(self.events.len());
        if self.expire == point {
            self.now += TTL;
        }
        if self.cancel == point {
            std::future::pending::<()>().await;
        }
    }
}

impl Control for Fake {
    fn now(&self) -> Instant {
        self.now
    }
    fn owns(&mut self, i: &Inputs) -> bool {
        i.instance == 1
            && i.balancer == "group"
            && self.restart.is_none_or(|at| self.events.len() < at)
    }
    fn unchanged(&self, i: &Inputs) -> bool {
        i.config == [1] && i.generation == "up 1" && i.active == "a" && i.spare == "b"
    }
    async fn selection(&mut self) -> Option<String> {
        self.point("read").await;
        (self.missing != Some(self.events.len())).then(|| self.selected.clone())
    }
    async fn select(&mut self, target: &str) -> bool {
        let reset = target.is_empty();
        self.point(if reset { "reset" } else { "switch" }).await;
        if reset && self.reset_failed {
            return false;
        }
        self.selected = target.into();
        self.point("applied").await;
        reset || !self.lost_ack
    }
    async fn verify(&mut self, _: &Trial) -> bool {
        self.point("verify").await;
        if self.takeover {
            self.selected = "operator".into();
        }
        self.point("response").await;
        self.healthy
    }
}

#[tokio::test]
async fn stale_or_mismatched_inputs_and_existing_override_veto_writes() {
    let mut session = Session::new(Fake::new());
    let now = session.control.now;
    for changed in [
        Inputs {
            generation: "up 2".into(),
            ..inputs(now)
        },
        Inputs {
            config: vec![2],
            ..inputs(now)
        },
        Inputs {
            active: "other".into(),
            ..inputs(now)
        },
    ] {
        let t = changed.confirmed("confirmed", Some("b"), TTL, now).unwrap();
        assert_eq!(session.run(t).await, Blocked);
    }
    assert!(session.control.events.is_empty());
    session.control.selected = "operator".into();
    assert_eq!(session.run(trial(now)).await, Blocked);
    assert_eq!(session.control.events, ["read"]);
    assert_eq!(session.control.selected, "operator");
}

#[tokio::test]
async fn wrong_balancer_never_reads_or_writes() {
    let mut s = Session::new(Fake::new());
    let mut i = inputs(s.control.now);
    i.balancer = "other".into();
    let t = i
        .confirmed("confirmed", Some("b"), TTL, s.control.now)
        .unwrap();
    assert_eq!(s.run(t).await, StateUnknown);
    assert!(s.control.events.is_empty());
}

#[tokio::test]
async fn expiry_during_read_write_and_verification() {
    for point in [1, 3, 4, 6] {
        let mut s = Session::new(Fake {
            expire: Some(point),
            ..Fake::new()
        });
        let result = s.run(trial(s.control.now)).await;
        if point == 1 {
            assert_eq!(result, Blocked);
            assert_eq!(s.control.events, ["read"]);
        } else {
            assert_eq!(result, FailedAndRestored);
            assert_eq!(s.control.events.contains(&"verify"), point == 6);
        }
        assert!(s.control.selected.is_empty());
    }
}

#[tokio::test]
async fn lost_ack_is_read_back_before_one_reset() {
    let mut s = Session::new(Fake {
        lost_ack: true,
        ..Fake::new()
    });
    assert_eq!(s.run(trial(s.control.now)).await, FailedAndRestored);
    assert_eq!(
        s.control.events,
        [
            "read", "switch", "applied", "read", "read", "reset", "applied", "read"
        ]
    );
    assert!(s.control.selected.is_empty());
}

#[tokio::test]
async fn failed_probe_restores_only_owned_target() {
    for takeover in [false, true] {
        let mut s = Session::new(Fake {
            takeover,
            healthy: false,
            ..Fake::new()
        });
        let result = s.run(trial(s.control.now)).await;
        if takeover {
            assert_eq!(result, SelectionChanged);
            assert_eq!(s.control.selected, "operator");
            assert!(!s.control.events.contains(&"reset"));
        } else {
            assert_eq!(result, FailedAndRestored);
            assert!(s.control.selected.is_empty());
        }
    }
}

#[tokio::test]
async fn never_switch_or_reset_a_replacement_child() {
    for point in [0, 1, 3, 4, 6, 7] {
        let mut s = Session::new(Fake {
            restart: Some(point),
            ..Fake::new()
        });
        assert_eq!(s.run(trial(s.control.now)).await, StateUnknown);
        assert_eq!(s.control.events.contains(&"switch"), point > 1);
        assert!(!s.control.events.contains(&"reset"));
    }
}

async fn check_suspended(s: &mut Session<Fake>, expected: &str) {
    let count = s.control.events.len();
    assert_eq!(s.run(trial(s.control.now)).await, StateUnknown);
    assert_eq!(s.control.events.len(), count);
    assert_eq!(s.control.selected, expected);
    if !expected.is_empty() {
        assert!(!s.reconcile().await);
        s.control.selected.clear(); // fixture operator restores the baseline
    }
    assert!(s.reconcile().await);
    assert_eq!(s.run(trial(s.control.now)).await, VerifiedAndRestored);
}

#[tokio::test]
async fn missing_readback_and_failed_reset_suspend_session() {
    for (missing, expected) in [(1, ""), (4, "b"), (7, "b"), (10, "")] {
        let mut s = Session::new(Fake {
            missing: Some(missing),
            ..Fake::new()
        });
        assert_eq!(s.run(trial(s.control.now)).await, StateUnknown);
        assert_eq!(s.control.events.len(), missing);
        check_suspended(&mut s, expected).await;
    }
    let mut s = Session::new(Fake {
        reset_failed: true,
        ..Fake::new()
    });
    assert_eq!(s.run(trial(s.control.now)).await, StateUnknown);
    s.control.reset_failed = false;
    check_suspended(&mut s, "b").await;
}

#[test]
fn dropping_at_each_boundary_suspends_without_implicit_writes() {
    // Read, switch, applied, read, verify, response, read, reset, applied, read.
    for point in 1..=10 {
        let mut s = Session::new(Fake {
            cancel: Some(point),
            ..Fake::new()
        });
        let now = s.control.now;
        {
            let mut run = std::pin::pin!(s.run(trial(now)));
            assert!(
                run.as_mut()
                    .poll(&mut Context::from_waker(Waker::noop()))
                    .is_pending()
            );
        }
        assert!(s.suspended);
        assert_eq!(s.control.events.len(), point);
        assert_eq!(
            s.control.selected,
            if (3..=8).contains(&point) { "b" } else { "" }
        );
    }
}

#[tokio::test]
async fn a_takeover_requires_explicit_reconciliation() {
    let mut s = Session::new(Fake {
        takeover: true,
        ..Fake::new()
    });
    assert_eq!(s.run(trial(s.control.now)).await, SelectionChanged);
    assert!(s.suspended());
    assert!(!s.reconcile().await);
    s.control.selected.clear();
    assert!(s.reconcile().await);
}

#[tokio::test]
async fn expiry_cannot_mask_replaced_core() {
    let now = Instant::now();
    let mut session = Session::new(Fake {
        now: now + TTL,
        restart: Some(0),
        ..Fake::new()
    });
    assert_eq!(session.run(trial(now)).await, StateUnknown);
    assert!(session.suspended());
    assert!(session.control.events.is_empty());
}
