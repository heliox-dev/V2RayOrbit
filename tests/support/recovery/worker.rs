//! Independent, re-executed test processes. Only the fixture owner has an
//! Xray handle. Its private request queue serializes compare and write.
use super::*;
use std::io;

pub const GUARD: &str = "guard";
pub const CONTROL: &str = "controller";
const LIMITS: Limits = Limits {
    ttl: 3000,
    hold: 300,
    window: 60_000,
    switches: 1,
};

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub enum Op {
    Observe,
    Switch,
    Verify,
    Round,
    Restore,
}

#[derive(Serialize, Deserialize)]
pub struct Request {
    pub pid: u32,
    pub op: Op,
}

#[derive(Serialize, Deserialize)]
pub struct Reply {
    pub live: Live,
    pub proof: Option<Evidence>,
    pub healthy: [bool; 3],
}

pub fn publish(path: &Path, value: &impl Serialize) {
    journal::replace(path, &serde_json::to_vec(value).unwrap()).unwrap();
}

pub fn held(dir: &Path, role: &str) -> bool {
    matches!(journal::lock(&dir.join(role)), Err(e) if e.kind() == io::ErrorKind::WouldBlock)
}

struct Worker {
    role: String,
    dir: PathBuf,
}

impl Worker {
    fn call(&self, op: Op) -> Result<Reply, Fault> {
        let pid = std::process::id();
        let reply = self.dir.join(format!("reply-{pid}"));
        let request = self.dir.join(format!("{}-request", self.role));
        publish(&request, &Request { pid, op });
        let start = Instant::now();
        while !reply.exists() {
            if start.elapsed() > Duration::from_secs(8) {
                return Err(Fault::Unavailable);
            }
            thread::sleep(Duration::from_millis(5));
        }
        let bytes = fs::read(&reply).unwrap();
        fs::remove_file(reply).unwrap();
        serde_json::from_slice(&bytes).map_err(|_| Fault::Unavailable)
    }

    fn stage(&self, phase: Phase) {
        let path = self.dir.join("stage");
        publish(&path, &phase);
        wait_until(|| !path.exists());
    }

    fn guard(&self) -> Result<(), Fault> {
        let path = self.dir.join("lease");
        let ack = self.dir.join("ack");
        let mut failures = 0;
        let mut previous: Option<Lease> = None;
        let mut last_time = 0;
        loop {
            thread::sleep(Duration::from_millis(40));
            if !path.exists() && previous.is_none() {
                continue;
            }
            let lease = journal::load(&path).map_err(|_| Fault::Invalid)?;
            if let Some(old) = &previous
                && (lease.id != old.id
                    || lease.scope != old.scope
                    || lease.issued < old.issued
                    || lease.expires < old.expires
                    || lease.issued >= old.expires)
            {
                return Err(Fault::Invalid);
            }
            let live = match self.call(Op::Observe) {
                Ok(r) => r.live,
                Err(_) if failures < 3 => {
                    thread::sleep(Duration::from_millis(50 << failures));
                    failures += 1;
                    continue;
                }
                Err(e) => return Err(e),
            };
            failures = 0;
            // A lease can be renewed or damaged while the read is in flight.
            if journal::load(&path).map_err(|_| Fault::Invalid)? != lease {
                continue;
            }
            if live.now < last_time {
                return Err(Fault::Clock);
            }
            last_time = live.now;
            let stop = self.dir.join("freeze").exists();
            match reconcile(&lease, &live, stop) {
                Action::Suspend(f) => return Err(f),
                Action::Done
                    if live.now < lease.expires
                        && !stop
                        && held(&self.dir, CONTROL)
                        && live.owner.is_none()
                        && !ack.exists() =>
                {
                    journal::save(&ack, &lease).map_err(|_| Fault::Guard)?;
                }
                Action::Done if !held(&self.dir, CONTROL) || stop || live.now >= lease.expires => {
                    return Ok(());
                }
                Action::Clear => {
                    // Re-read under the owner's serialization point too. An
                    // intervening renewal must never be cleared by a stale tick.
                    let after = self.call(Op::Restore)?.live;
                    if reconcile(&lease, &after, true) != Action::Done {
                        return Err(Fault::Reset);
                    }
                    return Ok(());
                }
                _ => {}
            }
            previous = Some(lease);
        }
    }

    fn controller(&self) -> Result<(), Fault> {
        let mut machine = Controller::new(LIMITS);
        self.stage(Phase::Observing);
        let view = self.call(Op::Observe)?;
        let proof = view.proof.ok_or(Fault::Invalid)?;
        let path = self.dir.join("lease");
        if path.exists() || self.dir.join("freeze").exists() {
            return Err(Fault::Invalid);
        }
        let mut lease = machine.prepare(view.live.scope.config, &proof, &view.live)?;
        journal::save(&path, &lease).map_err(|_| Fault::Invalid)?;
        let ack = self.dir.join("ack");
        let wait = Instant::now();
        while !ack.exists() {
            if wait.elapsed() > Duration::from_secs(3) {
                return Err(Fault::Guard);
            }
            thread::sleep(Duration::from_millis(10));
        }
        let ack = journal::load(&ack).map_err(|_| Fault::Guard)?;
        machine.acknowledge(&lease, &ack, &self.call(Op::Observe)?.live)?;
        self.stage(machine.phase());
        if !held(&self.dir, GUARD) || self.dir.join("freeze").exists() {
            return Err(Fault::Guard);
        }
        machine.applied(&lease, &self.call(Op::Switch)?.live)?;
        self.stage(machine.phase());
        loop {
            if self.dir.join("freeze").exists() {
                break;
            }
            if !held(&self.dir, GUARD) {
                return Err(Fault::Guard);
            }
            let probe = self.call(Op::Verify)?;
            machine.verify(&mut lease, &probe.live, probe.healthy[0])?;
            if machine.phase() == Phase::Restoring {
                break;
            }
            journal::save(&path, &lease).map_err(|_| Fault::Invalid)?;
            self.stage(machine.phase());
            if self.dir.join("freeze").exists() {
                break;
            }
            let round = self.call(Op::Round)?;
            machine.primary_round(round.live.now, round.healthy)?;
            if machine.phase() == Phase::Restoring {
                break;
            }
            thread::sleep(Duration::from_millis(350));
        }
        machine.stop()?;
        journal::replace(&self.dir.join("freeze"), b"stop").unwrap();
        self.stage(machine.phase());
        wait_until(|| self.dir.join("guard-result").exists());
        machine.restored(&lease, &self.call(Op::Observe)?.live)?;
        Ok(())
    }
}

pub fn run(role: String, dir: PathBuf) {
    assert!(matches!(role.as_str(), GUARD | CONTROL));
    let Ok(_lock) = journal::lock(&dir.join(&role)) else {
        journal::replace(&dir.join("busy"), b"busy").unwrap();
        return;
    };
    let worker = Worker { role, dir };
    let result = if worker.role == GUARD {
        publish(&worker.dir.join("guard-pid"), &std::process::id());
        worker.guard()
    } else {
        worker.controller()
    };
    if result.is_err() && worker.role == CONTROL {
        worker.stage(Phase::Suspended);
    }
    publish(&worker.dir.join(format!("{}-result", worker.role)), &result);
}
