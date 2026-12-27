use super::*;
use Phase::*;
use Selection::*;

const ARGS: [&str; 4] = ["--ignored", "--exact", "supervised_recovery", "--nocapture"];

fn spawn(dir: &Path, role: &str) -> Process {
    Process::start(
        Command::new(env::current_exe().unwrap())
            .args(ARGS)
            .env("ORBIT_LAB_DIR", dir)
            .env("ORBIT_LAB_ROLE", role)
            .stdout(Stdio::null()),
    )
}

enum Guard {
    Local(Process),
    Procd(String),
}

impl Guard {
    fn start(dir: &Path) -> Self {
        let guard = if env::var_os("ORBIT_TEST_PROCD").is_some() {
            let name = format!("orbit-lab-{}", std::process::id());
            let mut cmd = vec![env::current_exe().unwrap().to_str().unwrap().to_owned()];
            cmd.extend(ARGS.map(String::from));
            let spec = json!({"name":name, "instances":{"guard":{
                "command":cmd,"env":{"ORBIT_LAB_DIR":dir,"ORBIT_LAB_ROLE":GUARD},
                "respawn":["3600","1","3"],"stderr":true
            }}});
            assert!(
                Command::new("ubus")
                    .args(["call", "service", "set", &spec.to_string()])
                    .status()
                    .unwrap()
                    .success()
            );
            Self::Procd(name)
        } else {
            Self::Local(spawn(dir, GUARD))
        };
        wait_until(|| dir.join("guard-pid").exists() && held(dir, GUARD));
        guard.check_service(dir);
        guard
    }

    fn check_service(&self, dir: &Path) {
        if let Self::Procd(name) = self {
            let status = Process::capture(Command::new("ubus").args([
                "call",
                "service",
                "list",
                &json!({"name":name}).to_string(),
            ]));
            let status: Value = serde_json::from_str(&status).unwrap();
            let instance = &status[name]["instances"]["guard"];
            assert_eq!(instance["running"], true);
            assert_eq!(instance["pid"], read::<u32>(&dir.join("guard-pid")));
        }
    }

    fn crash(&mut self, dir: &Path) {
        let pid = fs::read_to_string(dir.join("guard-pid")).unwrap();
        match self {
            Self::Local(p) => {
                p.0.kill().unwrap();
                p.wait();
                *p = spawn(dir, GUARD);
            }
            Self::Procd(_) => {
                assert!(
                    Command::new("kill")
                        .args(["-9", &pid])
                        .status()
                        .unwrap()
                        .success()
                );
            }
        }
        wait_until(|| {
            fs::read_to_string(dir.join("guard-pid")).unwrap() != pid && held(dir, GUARD)
        });
        self.check_service(dir);
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        if let Self::Procd(name) = self {
            let _ = Command::new("ubus")
                .args([
                    "call",
                    "service",
                    "delete",
                    &json!({"name":name}).to_string(),
                ])
                .status();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Case {
    Kill(Phase),
    LostReply,
    GuardLoss,
    GuardBeforeSwitch,
    Both,
    Partial,
    Corrupt,
    Restart,
    StaleBoot,
    Config,
    ApiTimeout,
    TimeRollback,
    Wan,
    Manual,
    SameTag,
    Contender,
    Freeze,
    Unhealthy,
    Return,
    ResetFailure,
}
use Case::*;

struct Owner<'a, 'b> {
    lab: &'a mut Fixture<'b>,
    dir: PathBuf,
    origin: Instant,
    offset: u64,
    scope: Scope,
    token: Option<u64>,
    case: Case,
    writes: Vec<Selection>,
    retries: usize,
    last_change: Option<Instant>,
    timings: Vec<(Selection, u128)>,
}

impl Owner<'_, '_> {
    fn live(&mut self) -> Option<Live> {
        let mut scope = self.scope.clone();
        scope.core = self.lab.core.instance;
        if !self.lab.unchanged() {
            scope.config = 0;
        }
        if fs::read(self.lab.core.root.join("wan")).ok().as_deref() != Some(b"up 1") {
            scope.wan = 0;
        }
        let selected = self.lab.selection()?;
        let now = self.origin.elapsed().as_millis() as u64 + self.offset;
        Some(Live {
            now,
            scope,
            selected,
            owner: self.token,
            exclusive: self.lab.core.alive(),
        })
    }

    fn measure(&mut self) -> (Selection, u16) {
        let (path, code) = self.lab.probe(false, 0);
        if code == 204
            && let Some(start) = self.last_change.take()
        {
            self.timings.push((path, start.elapsed().as_millis()));
        }
        (path, code)
    }

    fn write(&mut self, selected: Selection) {
        let tag = if selected == Spare { "node-b" } else { "" };
        self.writes.push(selected);
        self.last_change = Some(Instant::now());
        assert!(
            self.lab
                .rt
                .block_on(self.lab.core.write_tag(&self.lab.channel, tag))
        );
    }

    // Only the owner holds the child handle. Validate every dispatch here,
    // including late requests queued before a worker died or a lease changed.
    fn serve(&mut self, role: &str, op: &Op) -> Option<Reply> {
        if self.case == ApiTimeout && role == GUARD && self.token.is_some() {
            self.retries += 1;
            // Withhold the adapter response until the injected RPC deadline.
            self.lab.rt.block_on(async {
                assert!(
                    tokio::time::timeout(Duration::from_millis(100), std::future::pending::<()>())
                        .await
                        .is_err()
                );
            });
            return None;
        }
        let mut live = self.live()?;
        let mut healthy = [false; 3];
        let lease = self.dir.join("lease");
        let mut proof = None;
        match op {
            Op::Observe if role == CONTROL && self.writes.is_empty() => {
                proof = Some(Evidence {
                    started: 0,
                    opted_in: true,
                    confirmed_spare: true,
                    approved_paths: true,
                    locked: self.dir.join("freeze").exists(),
                    scope: self.scope.clone(),
                });
            }
            Op::Switch if role == CONTROL => {
                let pending = journal::load(&lease).ok()?;
                if !held(&self.dir, CONTROL)
                    || !held(&self.dir, GUARD)
                    || self.dir.join("freeze").exists()
                    || journal::load(&self.dir.join("ack")).ok().as_ref() != Some(&pending)
                    || live.now >= 10_000
                    || live.now >= pending.expires
                    || !self.writes.is_empty()
                    || pending.id != self.scope.config
                    || reconcile(&pending, &live, false) != Action::Done
                {
                    return None;
                }
                self.token = Some(pending.id);
                self.write(Spare);
                live = self.live()?;
            }
            Op::Restore if role == GUARD => {
                let current = journal::load(&lease).ok()?;
                if !held(&self.dir, GUARD)
                    || reconcile(&current, &live, self.dir.join("freeze").exists()) != Action::Clear
                {
                    return None;
                }
                if self.case != ResetFailure {
                    self.write(Automatic);
                    self.token = None;
                    live = self.live()?;
                    assert_eq!(live.selected, Automatic);
                    assert_eq!(self.measure().0, Primary);
                }
            }
            Op::Verify if role == CONTROL => {
                healthy[0] = self.measure() == (Spare, 204);
                live = self.live()?;
            }
            Op::Round if role == CONTROL => {
                healthy = [0, 1, 2].map(|i| self.lab.probe(true, i) == (Primary, 204));
                live = self.live()?;
            }
            Op::Observe => {}
            _ => return None,
        }
        Some(Reply {
            live,
            proof,
            healthy,
        })
    }

    fn drive(&mut self) {
        let mut guard = Some(Guard::start(&self.dir));
        let mut controller = Some(spawn(&self.dir, CONTROL));
        let mut injected = false;
        let mut active = 0;
        let mut gap = None;
        let mut done = false;
        let start = Instant::now();
        while !done {
            assert!(
                start.elapsed() < Duration::from_secs(30),
                "timeout {:?}",
                self.case
            );
            for role in [CONTROL, GUARD] {
                let path = self.dir.join(format!("{role}-request"));
                if !path.exists() {
                    continue;
                }
                let req: Request = read(&path);
                fs::remove_file(path).unwrap();
                let reply = self.serve(role, &req.op);
                if self.case == LostReply && req.op == Op::Switch {
                    drop(controller.take());
                    injected = true;
                    // Let this lease expire in real time, with no clock injection.
                    continue;
                }
                publish(&self.dir.join(format!("reply-{}", req.pid)), &reply);
            }
            let stage = self.dir.join("stage");
            if stage.exists() {
                let phase: Phase = read(&stage);
                if phase == Active {
                    active += 1;
                }
                if self.case == Kill(phase) {
                    injected = true;
                    drop(controller.take());
                    if phase == Observing {
                        done = true;
                    }
                    self.offset += 3100;
                } else if phase == Verifying && matches!(self.case, Unhealthy | Kill(Restoring)) {
                    self.lab.b.set([503; 3]);
                } else if phase == Prepared && self.case == Kill(Suspended) {
                    journal::replace(&self.dir.join("freeze"), b"stop").unwrap();
                } else if self.case == GuardBeforeSwitch && phase == Prepared {
                    drop(guard.take());
                    wait_until(|| !held(&self.dir, GUARD));
                } else if self.case == GuardBeforeSwitch && phase == Suspended {
                    injected = true;
                    guard = Some(Guard::start(&self.dir));
                } else if phase == Active && !injected {
                    injected = true;
                    match self.case {
                        Return => self.lab.a.set([204; 3]),
                        Freeze => journal::replace(&self.dir.join("freeze"), b"stop").unwrap(),
                        Contender => {
                            assert!(spawn(&self.dir, CONTROL).wait().success());
                            assert!(self.dir.join("busy").exists());
                            journal::replace(&self.dir.join("freeze"), b"stop").unwrap();
                        }
                        GuardLoss => {
                            let start = Instant::now();
                            guard.as_mut().unwrap().crash(&self.dir);
                            gap = Some(start.elapsed().as_millis());
                            journal::replace(&self.dir.join("freeze"), b"stop").unwrap();
                        }
                        case => {
                            drop(controller.take());
                            match case {
                                Both => {
                                    drop(guard.take());
                                    wait_until(|| !held(&self.dir, GUARD));
                                    let start = Instant::now();
                                    thread::sleep(Duration::from_millis(250));
                                    assert_eq!(self.measure(), (Spare, 204));
                                    guard = Some(Guard::start(&self.dir));
                                    gap = Some(start.elapsed().as_millis());
                                }
                                Restart => {
                                    self.lab.core.restart();
                                    self.lab.channel =
                                        self.lab.rt.block_on(trial::connect(self.lab.core.api));
                                    self.token = None;
                                }
                                ApiTimeout => {}
                                StaleBoot => {
                                    drop(guard.take());
                                    wait_until(|| !held(&self.dir, GUARD));
                                    self.scope.boot = self.scope.boot.wrapping_add(1);
                                    guard = Some(Guard::start(&self.dir));
                                }
                                Config => fs::write(self.lab.core.root.join("monitor.json"), b"{}")
                                    .unwrap(),
                                TimeRollback => {
                                    self.origin = Instant::now();
                                }
                                Wan => fs::write(self.lab.core.root.join("wan"), "up 2").unwrap(),
                                Partial => fs::write(self.dir.join("lease.tmp"), b"{").unwrap(),
                                Corrupt => fs::write(self.dir.join("lease"), b"{").unwrap(),
                                Manual | SameTag => {
                                    self.lab.core.select(if case == Manual {
                                        "node-a"
                                    } else {
                                        "node-b"
                                    });
                                    self.token = None;
                                }
                                ResetFailure => {}
                                _ => unreachable!(),
                            }
                            if case != TimeRollback {
                                self.offset += 3100;
                            }
                        }
                    }
                }
                fs::remove_file(stage).unwrap();
            }
            if self.dir.join("guard-result").exists()
                && (controller.is_none() || self.dir.join("controller-result").exists())
            {
                done = true;
            }
            thread::sleep(Duration::from_millis(5));
        }
        drop(controller);
        drop(guard);
        wait_until(|| !held(&self.dir, GUARD) && !held(&self.dir, CONTROL));
        let result: Result<(), Fault> = if self.case == Kill(Observing) {
            Ok(())
        } else {
            read(&self.dir.join("guard-result"))
        };
        let (expected, selected, route, code, writes) = match self.case {
            Kill(Observing | Prepared | Suspended) | GuardBeforeSwitch => {
                (Ok(()), Automatic, Primary, 503, 0)
            }
            Restart => (Err(Fault::Identity), Automatic, Primary, 503, 1),
            Wan | Config | StaleBoot => (Err(Fault::Identity), Spare, Spare, 204, 1),
            Manual => (Err(Fault::Selection), Primary, Primary, 503, 1),
            SameTag => (Err(Fault::Selection), Spare, Spare, 204, 1),
            ApiTimeout => (Err(Fault::Unavailable), Spare, Spare, 204, 1),
            Corrupt => (Err(Fault::Invalid), Spare, Spare, 204, 1),
            TimeRollback => (Err(Fault::Clock), Spare, Spare, 204, 1),
            ResetFailure => (Err(Fault::Reset), Spare, Spare, 204, 1),
            Return => (Ok(()), Automatic, Primary, 204, 2),
            _ => (Ok(()), Automatic, Primary, 503, 2),
        };
        assert_eq!(result, expected, "{:?}", self.case);
        if self.dir.join("controller-result").exists() {
            let controller: Result<(), Fault> = read(&self.dir.join("controller-result"));
            assert_eq!(
                controller,
                if self.case == GuardBeforeSwitch {
                    Err(Fault::Guard)
                } else {
                    Ok(())
                }
            );
        }
        assert!(injected || self.case == Unhealthy);
        if self.case == Return {
            assert!(active >= 2 && self.timings.last().unwrap().0 == Primary);
        }
        if self.case == ApiTimeout {
            assert_eq!(self.retries, 4);
        }
        assert_eq!(self.writes, [Spare, Automatic][..writes]);
        assert_eq!(self.lab.selection(), Some(selected));
        let native = self.lab.core.selection();
        assert_eq!(
            native,
            match selected {
                Automatic => "",
                Primary => "node-a",
                Spare => "node-b",
                _ => unreachable!(),
            }
        );
        assert_eq!(self.measure(), (route, code));
        println!(
            "recovery {:?} {result:?} writes={writes} override={selected:?} next={route:?}/{code} verified_ms={:?} gap_ms={gap:?}",
            self.case, self.timings
        );
        if selected != Automatic {
            self.lab.core.select("-r");
        }
    }
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> T {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

pub fn exercise(lab: &mut Fixture) {
    // The Windows fixture uses its process lifetime as the boot boundary.
    let boot = if cfg!(target_os = "linux") {
        let id = fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
        u64::from_str_radix(&id.replace('-', "")[..16], 16).unwrap()
    } else {
        u64::from(std::process::id())
    };
    for (n, case) in [
        Kill(Observing),
        Kill(Prepared),
        Kill(Verifying),
        Kill(Active),
        Kill(Restoring),
        Kill(Suspended),
        LostReply,
        GuardLoss,
        GuardBeforeSwitch,
        Both,
        Partial,
        Corrupt,
        Restart,
        StaleBoot,
        Config,
        ApiTimeout,
        TimeRollback,
        Wan,
        Manual,
        SameTag,
        Contender,
        Freeze,
        Unhealthy,
        Return,
        ResetFailure,
    ]
    .into_iter()
    .enumerate()
    {
        let dir = lab.core.root.join(format!("case-{n}"));
        fs::create_dir(&dir).unwrap();
        let scope = Scope {
            boot,
            core: lab.core.instance,
            config: n as u64 + 1,
            wan: 1,
            group: lab.core.group.into(),
        };
        let origin = Instant::now();
        lab.confirm();
        Owner {
            lab,
            dir,
            scope,
            origin,
            offset: 0,
            token: None,
            case,
            writes: vec![],
            retries: 0,
            last_change: None,
            timings: vec![],
        }
        .drive();
    }
}
