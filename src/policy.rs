use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultKind {
    Verified,
    UnexpectedStatus,
    Timeout,
    Transport,
    Unknown,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Sample {
    pub result: ResultKind,
    pub elapsed_ms: u64,
}
impl Sample {
    pub fn good(self) -> bool {
        self.result == ResultKind::Verified
    }
}

#[derive(Default, Debug, Serialize)]
pub struct Round {
    pub pairs: [Option<[Sample; 2]>; 3],
}
impl Round {
    pub fn votes(&self) -> usize {
        self.pairs
            .iter()
            .flatten()
            .filter(|[a, b]| !a.good() && a.result != ResultKind::Unknown && b.good())
            .count()
    }
    pub fn confirmed(&self) -> bool {
        self.votes() >= 2
    }
    pub fn all_failed(&self) -> bool {
        self.pairs.iter().all(|pair| {
            pair.is_some_and(|p| {
                p.iter()
                    .all(|s| !s.good() && s.result != ResultKind::Unknown)
            })
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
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
}
pub fn decide(rounds: &[Round], block: Option<Reason>) -> Reason {
    if let Some(reason) = block {
        return reason;
    }
    if rounds.last().is_some_and(Round::all_failed) {
        return Reason::SharedFailure;
    }
    if rounds.len() == 2 && rounds.iter().all(Round::confirmed) {
        Reason::Confirmed
    } else {
        Reason::Inconclusive
    }
}

#[derive(Debug)]
pub struct Budget {
    pub used: u32,
    pub limit: u32,
}
impl Budget {
    pub fn take(&mut self, n: u32) -> bool {
        if n > self.limit.saturating_sub(self.used) {
            return false;
        }
        self.used += n;
        true
    }
}
