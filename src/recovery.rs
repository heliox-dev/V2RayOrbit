//! Pure policy for the disposable recovery lab. Time is monotonic milliseconds
//! in the live owner's clock domain. No production transport is linked here.
use serde::{Deserialize, Serialize};
pub mod journal;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Observing,
    Prepared,
    Verifying,
    Active,
    Restoring,
    Suspended,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fault {
    Unavailable,
    Identity,
    Selection,
    Expired,
    Clock,
    Invalid,
    Limit,
    Reset,
    Guard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Selection {
    Automatic,
    Primary,
    Spare,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scope {
    pub boot: u64,
    pub core: u64,
    pub config: u64,
    pub wan: u64,
    pub group: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lease {
    pub version: u8,
    pub id: u64,
    pub scope: Scope,
    pub previous: Selection,
    pub target: Selection,
    pub issued: u64,
    pub expires: u64,
}

pub const MAX_LEASE_MS: u64 = 30_000;

impl Lease {
    pub fn valid(&self) -> bool {
        let s = &self.scope;
        self.version == 1
            && [self.id, s.boot, s.core, s.config, s.wan]
                .iter()
                .all(|n| *n != 0)
            && !s.group.is_empty()
            && s.group.len() <= 64
            && s.group
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            && self.previous == Selection::Automatic
            && self.target == Selection::Spare
            && self.expires > self.issued
            && self.expires - self.issued <= MAX_LEASE_MS
    }
}

/// Supplied by the live, exclusive owner of a disposable core. The owner
/// token is never reconstructed from the on-disk lease or the selected tag.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Live {
    pub now: u64,
    pub scope: Scope,
    pub selected: Selection,
    pub owner: Option<u64>,
    pub exclusive: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Wait,
    Clear,
    Done,
    Suspend(Fault),
}

pub fn reconcile(lease: &Lease, live: &Live, stop: bool) -> Action {
    if !lease.valid() {
        return Action::Suspend(Fault::Invalid);
    }
    if !live.exclusive || live.scope != lease.scope {
        return Action::Suspend(Fault::Identity);
    }
    if live.now < lease.issued {
        return Action::Suspend(Fault::Clock);
    }
    match (live.selected, live.owner) {
        (Selection::Automatic, None) => Action::Done,
        (Selection::Spare, Some(id)) if id == lease.id => {
            if stop || live.now >= lease.expires {
                Action::Clear
            } else {
                Action::Wait
            }
        }
        _ => Action::Suspend(Fault::Selection),
    }
}

#[derive(Clone, Copy)]
pub struct Limits {
    pub ttl: u64,
    pub hold: u64,
    pub window: u64,
    pub switches: usize,
}

/// Fresh evidence from the monitor and the separately validated lab topology.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Evidence {
    pub opted_in: bool,
    pub confirmed_spare: bool,
    pub approved_paths: bool,
    pub locked: bool,
    pub started: u64,
    pub scope: Scope,
}

pub struct Controller {
    phase: Phase,
    bound: Option<Lease>,
    decision_until: u64,
    limits: Limits,
    changes: std::collections::VecDeque<u64>,
    last: u64,
    active_since: u64,
    first_round: Option<u64>,
}

impl Controller {
    pub fn new(limits: Limits) -> Self {
        Self {
            phase: Phase::Observing,
            bound: None,
            decision_until: 0,
            limits,
            changes: Default::default(),
            last: 0,
            active_since: 0,
            first_round: None,
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn stop(&mut self) -> Result<(), Fault> {
        if !matches!(
            self.phase,
            Phase::Verifying | Phase::Active | Phase::Restoring
        ) {
            return self.suspend(Fault::Invalid);
        }
        self.phase = Phase::Restoring;
        Ok(())
    }

    fn clock(&mut self, now: u64) -> Result<(), Fault> {
        if now < self.last {
            return self.suspend(Fault::Clock);
        }
        self.last = now;
        Ok(())
    }

    fn suspend<T>(&mut self, reason: Fault) -> Result<T, Fault> {
        self.phase = Phase::Suspended;
        Err(reason)
    }

    /// Issue a pending record. No switch is permitted until acknowledge().
    pub fn prepare(&mut self, id: u64, proof: &Evidence, live: &Live) -> Result<Lease, Fault> {
        self.clock(live.now)?;
        if self.phase != Phase::Observing
            || self.bound.is_some()
            || !proof.opted_in
            || !proof.confirmed_spare
            || !proof.approved_paths
            || proof.locked
            || proof.scope != live.scope
            || !live.exclusive
            || live.owner.is_some()
            || live.selected != Selection::Automatic
            || self.limits.window == 0
        {
            return self.suspend(Fault::Invalid);
        }
        self.decision_until = proof.started.checked_add(10_000).ok_or(Fault::Clock)?;
        if live.now < proof.started || live.now >= self.decision_until {
            return Err(Fault::Expired);
        }
        while self
            .changes
            .front()
            .is_some_and(|t| live.now - t >= self.limits.window)
        {
            self.changes.pop_front();
        }
        if self.changes.len() >= self.limits.switches {
            return Err(Fault::Limit);
        }
        let lease = Lease {
            version: 1,
            id,
            scope: live.scope.clone(),
            previous: Selection::Automatic,
            target: Selection::Spare,
            issued: live.now,
            expires: live.now.checked_add(self.limits.ttl).ok_or(Fault::Clock)?,
        };
        if !lease.valid() {
            return self.suspend(Fault::Invalid);
        }
        self.bound = Some(lease.clone());
        Ok(lease)
    }

    pub fn acknowledge(&mut self, pending: &Lease, ack: &Lease, live: &Live) -> Result<(), Fault> {
        self.clock(live.now)?;
        if self.phase != Phase::Observing
            || self.bound.as_ref() != Some(pending)
            || live.now >= self.decision_until
            || ack != pending
            || live.now >= pending.expires
            || reconcile(pending, live, false) != Action::Done
        {
            return self.suspend(Fault::Guard);
        }
        self.phase = Phase::Prepared;
        self.changes.push_back(live.now);
        Ok(())
    }

    pub fn applied(&mut self, lease: &Lease, live: &Live) -> Result<(), Fault> {
        self.clock(live.now)?;
        if self.phase != Phase::Prepared
            || self.bound.as_ref() != Some(lease)
            || reconcile(lease, live, false) != Action::Wait
        {
            return self.suspend(Fault::Selection);
        }
        self.phase = Phase::Verifying;
        Ok(())
    }

    /// Each renewal needs new path evidence and a matching live owner.
    pub fn verify(
        &mut self,
        lease: &mut Lease,
        live: &Live,
        reached_spare_204: bool,
    ) -> Result<(), Fault> {
        self.clock(live.now)?;
        if !matches!(self.phase, Phase::Verifying | Phase::Active)
            || self.bound.as_ref() != Some(lease)
        {
            return self.suspend(Fault::Invalid);
        }
        match reconcile(lease, live, false) {
            Action::Wait if reached_spare_204 => {
                if self.phase == Phase::Verifying {
                    self.active_since = live.now;
                    self.first_round = None;
                }
                let end = live.now.checked_add(self.limits.ttl).ok_or(Fault::Clock)?;
                lease.issued = live.now;
                lease.expires = end;
                self.bound = Some(lease.clone());
                self.phase = Phase::Active;
            }
            Action::Wait | Action::Clear => self.phase = Phase::Restoring,
            _ => return self.suspend(Fault::Selection),
        }
        Ok(())
    }

    /// Two independent rounds, each with a majority of verified primary
    /// responses. Failed rounds reset the streak. A stop bypasses hold time.
    pub fn primary_round(&mut self, now: u64, verified: [bool; 3]) -> Result<(), Fault> {
        self.clock(now)?;
        if self.phase != Phase::Active {
            return self.suspend(Fault::Invalid);
        }
        if self.bound.as_ref().is_none_or(|lease| now >= lease.expires) {
            self.phase = Phase::Restoring;
            self.first_round = None;
            return Ok(());
        }
        if now - self.active_since < self.limits.hold
            || verified.into_iter().filter(|v| *v).count() < 2
        {
            self.first_round = None;
        } else if let Some(first) = self.first_round.filter(|t| now - t < 10_000) {
            if now - first >= 1000 {
                self.phase = Phase::Restoring;
            }
        } else {
            self.first_round = Some(now);
        }
        Ok(())
    }

    pub fn restored(&mut self, lease: &Lease, live: &Live) -> Result<(), Fault> {
        self.clock(live.now)?;
        if self.phase != Phase::Restoring
            || self.bound.as_ref() != Some(lease)
            || reconcile(lease, live, true) != Action::Done
        {
            return self.suspend(Fault::Reset);
        }
        self.bound = None;
        self.phase = Phase::Observing;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
