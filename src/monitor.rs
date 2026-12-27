use crate::{
    config::Config,
    policy::{Budget, Reason, Round, Sample, decide},
    probe::Probes,
    xray,
};
use serde::Serialize;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Serialize)]
pub struct Report {
    pub schema_version: u8,
    pub manual_lock: bool,
    pub duration_ms: u64,
    pub requests_remaining: u32,
    pub timestamp_unix: u64,
    pub sequence: u64,
    pub target_index: usize,
    pub spare_target_index: Option<usize>,
    pub active: Option<Sample>,
    pub spare: Option<Sample>,
    pub rounds: Vec<Round>,
    pub hints: Option<xray::Hints>,
    pub requests_used: u32,
    pub reason: Reason,
    pub proposal: Option<String>,
    pub valid_for_s: u64,
}

pub fn epoch(cfg: &Config) -> Option<String> {
    match &cfg.wan_file {
        None => Some("up standalone".into()),
        Some(file) => {
            use std::io::Read;
            let mut buf = [0; 257];
            let mut input = std::fs::File::open(file).ok()?;
            let mut n = 0;
            while n < buf.len() {
                let size = input.read(&mut buf[n..]).ok()?;
                if size == 0 {
                    break;
                }
                n += size;
            }
            if n == buf.len() {
                return None;
            }
            let line = std::str::from_utf8(&buf[..n]).ok()?;
            let token = line.strip_suffix('\n').unwrap_or(line);
            let token = token
                .strip_suffix('\r')
                .unwrap_or(token)
                .strip_prefix("up ")?;
            (!token.is_empty() && token.bytes().all(|b| b.is_ascii_graphic()))
                .then(|| line.to_owned())
        }
    }
}

async fn changed(cfg: &Config, initial: &Option<String>) {
    if cfg.wan_file.is_none() {
        return std::future::pending().await;
    }
    loop {
        tokio::time::sleep(Duration::from_millis(200)).await;
        if &epoch(cfg) != initial {
            return;
        }
    }
}
pub struct Monitor {
    probes: Probes,
    budget: Budget,
    window: Instant,
    sequence: u64,
    next_spare: Instant,
    spare_index: usize,
    failures: u32,
}
impl Monitor {
    pub fn new(cfg: &Config) -> Result<Self, &'static str> {
        Ok(Self {
            probes: Probes::new(cfg)?,
            budget: Budget {
                used: 0,
                limit: cfg.request_limit,
            },
            window: Instant::now(),
            sequence: 0,
            next_spare: Instant::now(),
            spare_index: 0,
            failures: 0,
        })
    }

    async fn sweep(&mut self, cfg: &Config, r: &mut Report) -> Reason {
        let target = &cfg.targets[r.target_index];
        if !self.budget.take(1) {
            return Reason::BudgetExhausted;
        }
        let active = self.probes.check(0, target);
        if Instant::now() >= self.next_spare && self.budget.take(1) {
            let started = Instant::now();
            let (a, b) = tokio::join!(active, self.probes.check(1, &cfg.targets[self.spare_index]));
            r.spare_target_index = Some(self.spare_index);
            self.spare_index = (self.spare_index + 1) % cfg.targets.len();
            r.active = Some(a);
            r.spare = Some(b);
            self.next_spare = started + Duration::from_secs(cfg.profile.intervals().1);
        } else {
            r.active = Some(active.await)
        }
        if cfg.manual_lock {
            return Reason::ManualLock;
        }
        if r.active.is_some_and(Sample::good) {
            return Reason::Healthy;
        }
        if let Err(why) = xray::verify(cfg).await {
            return why;
        }
        for idx in 0..2 {
            if idx > 0 {
                tokio::time::sleep(Duration::from_secs(1)).await
            }
            let mut round = Round::default();
            for (i, url) in cfg.targets.iter().enumerate() {
                if !self.budget.take(2) {
                    r.rounds.push(round);
                    return Reason::BudgetExhausted;
                }
                let (a, b) = tokio::join!(self.probes.check(0, url), self.probes.check(1, url));
                round.pairs[i] = Some([a, b]);
                if round.confirmed() {
                    break;
                }
            }
            let pass = round.confirmed();
            r.rounds.push(round);
            if !pass {
                break;
            }
        }
        let block = if r.rounds.len() == 2 && r.rounds[1].confirmed() {
            xray::verify(cfg).await.err()
        } else {
            None
        };
        decide(&r.rounds, block)
    }

    pub async fn cycle(&mut self, cfg: &Config) -> Report {
        let started = Instant::now();
        let generation = epoch(cfg);
        if self.window.elapsed() >= Duration::from_secs(86400) {
            self.window = Instant::now();
            self.budget.used = 0;
        }
        let mut r = Report {
            schema_version: 1,
            manual_lock: cfg.manual_lock,
            duration_ms: 0,
            requests_remaining: 0,
            timestamp_unix: 0,
            sequence: self.sequence,
            target_index: (self.sequence % 3) as usize,
            spare_target_index: None,
            active: None,
            spare: None,
            rounds: vec![],
            hints: None,
            requests_used: 0,
            reason: Reason::WanDown,
            proposal: None,
            valid_for_s: 0,
        };
        self.sequence += 1;
        if generation.is_some() && self.budget.used >= self.budget.limit {
            r.reason = Reason::BudgetExhausted;
        } else if generation.is_some() {
            let limit = Duration::from_millis(cfg.timeout_ms * 7 + 6500);
            r.reason = tokio::select! {
                _=changed(cfg,&generation)=>Reason::NetworkChanged,
                outcome=tokio::time::timeout(limit,async {
                    // Optional hints may finish alongside probes, never delay a decision.
                    let mut sweep = std::pin::pin!(self.sweep(cfg,&mut r));
                    tokio::select! {
                        biased;
                        result = &mut sweep => (result, None),
                        hints = xray::hints(cfg) => (sweep.await, hints),
                    }
                })=> {
                    let (reason, hints) = outcome.unwrap_or((Reason::Stale,None));
                    r.hints = hints;
                    reason
                },
            };
            if epoch(cfg) != generation {
                r.reason = Reason::NetworkChanged
            }
        }
        if r.reason == Reason::Confirmed {
            r.proposal = Some(cfg.spare.outbound.clone());
            r.valid_for_s = 10;
        }
        r.timestamp_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        r.requests_used = self.budget.used;
        r.requests_remaining = self.budget.limit.saturating_sub(self.budget.used);
        r.duration_ms = started.elapsed().as_millis() as u64;
        r
    }

    pub async fn wait(
        &mut self,
        cfg: &Config,
        r: &Report,
        started: Instant,
        initial: Option<String>,
    ) {
        let interval = cfg.profile.intervals().0;
        self.failures = if matches!(r.reason, Reason::SharedFailure | Reason::WanDown) {
            (self.failures + 1).min(6)
        } else {
            0
        };
        let wait = Duration::from_secs((interval << self.failures).min(300))
            .saturating_sub(started.elapsed())
            .max(Duration::from_secs(1));
        tokio::select! {
            _=changed(cfg,&initial)=> {
                self.next_spare=Instant::now();
                self.failures=0;
                tokio::time::sleep(Duration::from_secs(1)).await;
            },
            _=tokio::time::sleep(wait)=>{}
        }
    }
}
