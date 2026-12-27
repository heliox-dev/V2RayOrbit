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

/// Captured before starting the monitor. Never reconstruct this from a report.
/// Deliberately neither Clone nor Debug. Configuration bytes stay private.
pub struct Inputs {
    pub config: Vec<u8>,
    pub generation: String,
    pub active: String,
    pub spare: String,
    pub balancer: String,
    pub instance: u64,
    pub started: Instant,
}

pub struct Trial {
    inputs: Inputs,
    expires: Instant,
}

impl Inputs {
    pub fn confirmed(
        self,
        reason: &str,
        proposal: Option<&str>,
        ttl: Duration,
        now: Instant,
    ) -> Option<Trial> {
        let expires = self.started.checked_add(ttl)?;
        if reason != "confirmed"
            || proposal != Some(&self.spare)
            || self.config.is_empty()
            || self.instance == 0
            || self.active.trim().is_empty()
            || self.spare.trim().is_empty()
            || self.balancer.trim().is_empty()
            || self.active == self.spare
            || self.generation.strip_prefix("up ")?.trim().is_empty()
            || ttl > Duration::from_secs(10)
            || now < self.started
            || now >= expires
        {
            return None;
        }
        Some(Trial {
            inputs: self,
            expires,
        })
    }
}

pub trait Control {
    fn now(&self) -> Instant;
    /// Check the live child identity and the original, exclusive group.
    fn owns(&mut self, inputs: &Inputs) -> bool;
    /// Check configuration bytes, approved pair and WAN generation.
    fn unchanged(&self, inputs: &Inputs) -> bool;
    /// Empty means automatic selection. None means unknown state.
    fn selection(&mut self) -> impl Future<Output = Option<String>>;
    fn select(&mut self, target: &str) -> impl Future<Output = bool>;
    /// Open a new connection through the balanced inbound.
    fn verify(&mut self, trial: &Trial) -> impl Future<Output = bool>;
}

impl Trial {
    pub fn valid(&self, control: &impl Control) -> bool {
        let now = control.now();
        now >= self.inputs.started && now < self.expires && control.unchanged(&self.inputs)
    }

    async fn read(&self, control: &mut impl Control) -> Option<String> {
        if !control.owns(&self.inputs) {
            return None;
        }
        let tag = control.selection().await?;
        control.owns(&self.inputs).then_some(tag)
    }

    async fn execute(self, control: &mut impl Control) -> Outcome {
        use Outcome::*;
        // A slow restart can also exhaust the decision TTL. Loss of the
        // original child still requires reconciliation, even when expired.
        if !control.owns(&self.inputs) {
            return StateUnknown;
        }
        if !self.valid(control) {
            return Blocked;
        }
        match self.read(control).await {
            None => return StateUnknown,
            Some(tag) if !tag.is_empty() || !self.valid(control) => return Blocked,
            _ => {}
        }

        let target = &self.inputs.spare;
        let acknowledged = control.select(target).await;
        // A lost reply can still mean the override took effect.
        match self.read(control).await {
            None => return StateUnknown,
            Some(tag) if tag.is_empty() && !acknowledged => return StateUnknown,
            Some(tag) if tag != *target => return SelectionChanged,
            _ => {}
        }
        let verified = acknowledged
            && self.valid(control)
            && control.verify(&self).await
            && self.valid(control);

        // A stale decision cannot authorize verification. Restore only our own
        // override on the original child, even if the WAN or config changed.
        match self.read(control).await {
            None => return StateUnknown,
            Some(tag) if tag != *target => return SelectionChanged,
            _ => {}
        }
        let reset = control.select("").await;
        match self.read(control).await.as_deref() {
            Some("") if reset && verified => VerifiedAndRestored,
            Some("") if reset => FailedAndRestored,
            _ => StateUnknown,
        }
    }
}

/// One session for the entire lifetime of the exclusive lab balancer.
pub struct Session<C> {
    control: C,
    suspended: bool,
}

impl<C: Control> Session<C> {
    pub fn new(control: C) -> Self {
        Self {
            control,
            suspended: false,
        }
    }

    pub fn control_mut(&mut self) -> &mut C {
        &mut self.control
    }

    pub fn suspended(&self) -> bool {
        self.suspended
    }

    pub async fn run(&mut self, trial: Trial) -> Outcome {
        if self.suspended {
            return Outcome::StateUnknown;
        }
        // Arm before polling. Dropping the future must leave the session closed.
        self.suspended = true;
        let result = trial.execute(&mut self.control).await;
        self.suspended = matches!(result, Outcome::StateUnknown | Outcome::SelectionChanged);
        result
    }

    /// Explicit read-only reconciliation after the fixture has dealt with any
    /// outstanding RPCs. Never clear a surviving override based on its tag.
    pub async fn reconcile(&mut self) -> bool {
        self.suspended = true;
        self.suspended = self.control.selection().await.as_deref() != Some("");
        !self.suspended
    }
}

#[cfg(test)]
mod tests;
