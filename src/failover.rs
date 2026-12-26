//! Single-use failover trials. Only the disposable lab supplies a writer.
//! The caller owns an exclusive balancer. Xray has no atomic compare-and-set.
use std::time::{Duration, Instant};

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Blocked,
    VerifiedAndRestored,
    FailedAndRestored,
    SelectionChanged,
    StateUnknown,
}

/// A candidate created from a fresh monitor decision, bound to its WAN generation.
pub struct Trial {
    target: String,
    generation: String,
    expires: Instant,
}

impl Trial {
    pub fn confirmed(
        spare: &str,
        proposal: Option<&str>,
        generation: &str,
        issued: Instant,
        ttl: Duration,
    ) -> Option<Self> {
        if spare.is_empty()
            || proposal != Some(spare)
            || !generation.starts_with("up ")
            || generation[3..].trim().is_empty()
            || ttl.is_zero()
            || ttl > Duration::from_secs(10)
        {
            return None;
        }
        Some(Self {
            target: spare.into(),
            generation: generation.into(),
            expires: issued.checked_add(ttl)?,
        })
    }

    /// Consume the decision even on failure. Never retry an ambiguous write blindly.
    pub async fn run(self, control: &mut impl Control) -> Outcome {
        let allowed =
            |c: &dyn Guard| Instant::now() < self.expires && c.unchanged(&self.generation);
        match control.selection().await {
            None => return Outcome::StateUnknown,
            Some(tag) if !tag.is_empty() || !allowed(control) => return Outcome::Blocked,
            _ => {}
        }
        let acknowledged = control.select(&self.target).await;
        let verified = acknowledged
            && control.selection().await.as_deref() == Some(&self.target)
            && allowed(control)
            && control.verify().await
            && allowed(control);
        // Even a lost response may have applied the write. Read back before restoring.
        match control.selection().await {
            None => Outcome::StateUnknown,
            Some(tag) if tag != self.target => Outcome::SelectionChanged,
            Some(_) => {
                control.select("").await;
                match control.selection().await.as_deref() {
                    Some("") if verified => Outcome::VerifiedAndRestored,
                    Some("") => Outcome::FailedAndRestored,
                    _ => Outcome::StateUnknown,
                }
            }
        }
    }
}

pub trait Guard {
    /// Check the live manual lock, configuration and WAN generation.
    fn unchanged(&self, generation: &str) -> bool;
}
pub trait Control: Guard {
    /// Empty means automatic selection. None means unknown state.
    fn selection(&mut self) -> impl Future<Output = Option<String>>;
    fn select(&mut self, target: &str) -> impl Future<Output = bool>;
    /// Open a new connection through the balanced inbound.
    fn verify(&mut self) -> impl Future<Output = bool>;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Fake {
        selected: String,
        writes: Vec<String>,
        blocked: bool,
        lost_ack: bool,
        takeover: bool,
        reset_failed: bool,
    }
    impl Guard for Fake {
        fn unchanged(&self, generation: &str) -> bool {
            !self.blocked && generation == "up 1"
        }
    }
    impl Control for Fake {
        async fn selection(&mut self) -> Option<String> {
            Some(self.selected.clone())
        }
        async fn select(&mut self, target: &str) -> bool {
            self.writes.push(target.into());
            if target.is_empty() && self.reset_failed {
                return false;
            }
            self.selected = target.into();
            !self.lost_ack
        }
        async fn verify(&mut self) -> bool {
            if self.takeover {
                self.selected = "operator".into();
            }
            true
        }
    }
    fn trial() -> Trial {
        Trial::confirmed(
            "b",
            Some("b"),
            "up 1",
            Instant::now(),
            Duration::from_secs(10),
        )
        .unwrap()
    }
    #[test]
    fn rejects_missing_or_unexpected_proposals() {
        for value in [None, Some("unknown")] {
            assert!(
                Trial::confirmed("b", value, "up 1", Instant::now(), Duration::from_secs(10))
                    .is_none()
            );
        }
    }
    #[tokio::test]
    async fn stale_or_locked_never_writes() {
        let mut fake = Fake::default();
        let mut expired = trial();
        expired.expires = Instant::now();
        assert_eq!(expired.run(&mut fake).await, Outcome::Blocked);
        let mut changed = trial();
        changed.generation = "up 2".into();
        assert_eq!(changed.run(&mut fake).await, Outcome::Blocked);
        fake.blocked = true;
        assert_eq!(trial().run(&mut fake).await, Outcome::Blocked);
        assert!(fake.writes.is_empty());
    }
    #[tokio::test]
    async fn lost_write_ack_still_restores() {
        let mut fake = Fake {
            lost_ack: true,
            ..Fake::default()
        };
        assert_eq!(trial().run(&mut fake).await, Outcome::FailedAndRestored);
        assert_eq!(fake.writes, ["b", ""]);
    }
    #[tokio::test]
    async fn leave_operator_selection_alone() {
        let mut fake = Fake {
            takeover: true,
            ..Fake::default()
        };
        assert_eq!(trial().run(&mut fake).await, Outcome::SelectionChanged);
        assert_eq!(fake.writes, ["b"]);
        assert_eq!(fake.selected, "operator");
    }
    #[tokio::test]
    async fn reset_needs_readback() {
        let mut fake = Fake {
            reset_failed: true,
            ..Fake::default()
        };
        assert_eq!(trial().run(&mut fake).await, Outcome::StateUnknown);
    }
}
