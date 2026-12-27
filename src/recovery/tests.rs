use super::*;
fn setup() -> (Controller, Live, Evidence) {
    let scope = Scope {
        boot: 1,
        core: 2,
        wan: 3,
        config: 4,
        group: "test".into(),
    };
    (
        Controller::new(Limits {
            ttl: 5000,
            hold: 300,
            window: 10_000,
            switches: 1,
        }),
        Live {
            now: 100,
            scope: scope.clone(),
            selected: Selection::Automatic,
            owner: None,
            exclusive: true,
        },
        Evidence {
            opted_in: true,
            confirmed_spare: true,
            approved_paths: true,
            locked: false,
            started: 100,
            scope,
        },
    )
}

#[test]
fn rejects_stale_unapproved_or_nonexclusive() {
    for case in 0..10 {
        let (mut c, mut live, mut proof) = setup();
        match case {
            0 => proof.opted_in = false,
            1 => proof.confirmed_spare = false,
            2 => proof.approved_paths = false,
            3 => proof.locked = true,
            4 => proof.started += 1,
            5 => live.now += 10_000,
            6 => live.scope.wan += 1,
            7 => live.exclusive = false,
            8 => live.selected = Selection::Primary,
            _ => live.owner = Some(3),
        }
        assert!(c.prepare(1, &proof, &live).is_err());
    }
}

#[test]
fn ack_binds_exact_pending_record() {
    let (mut c, live, p) = setup();
    let lease = c.prepare(1, &p, &live).unwrap();
    let mut ack = lease.clone();
    ack.id += 1;
    assert_eq!(c.acknowledge(&lease, &ack, &live), Err(Fault::Guard));
    assert_eq!(c.phase, Phase::Suspended);
}

fn active() -> (Controller, Lease, Live, Evidence) {
    let (mut c, mut live, proof) = setup();
    let mut lease = c.prepare(7, &proof, &live).unwrap();
    c.acknowledge(&lease, &lease, &live).unwrap();
    live.selected = Selection::Spare;
    live.owner = Some(7);
    c.applied(&lease, &live).unwrap();
    live.now += 100;
    c.verify(&mut lease, &live, true).unwrap();
    (c, lease, live, proof)
}

#[test]
fn acknowledgement_cannot_replace_the_decision_or_extend_it() {
    let (mut c, mut live, proof) = setup();
    live.now = 10_099;
    let lease = c.prepare(4, &proof, &live).unwrap();
    live.now += 1;
    assert_eq!(c.acknowledge(&lease, &lease, &live), Err(Fault::Guard));
    let (mut c, live, _) = setup();
    assert_eq!(c.acknowledge(&lease, &lease, &live), Err(Fault::Guard));
    let (mut c, mut lease, live, _) = active();
    lease.expires += 1;
    assert_eq!(c.verify(&mut lease, &live, true), Err(Fault::Invalid));
}

#[test]
fn owner_identity_and_deadline_are_independent() {
    let (_, lease, mut live, _) = active();
    live.now = lease.expires - 1;
    assert_eq!(reconcile(&lease, &live, false), Action::Wait);
    assert_eq!(reconcile(&lease, &live, true), Action::Clear);
    live.now += 1;
    assert_eq!(reconcile(&lease, &live, false), Action::Clear);
    for case in 0..11 {
        let mut bad = live.clone();
        match case {
            0 => bad.owner = None,
            1 => bad.owner = Some(99),
            2 => bad.scope.boot += 1,
            3 => bad.scope.core += 1,
            4 => bad.scope.config += 1,
            5 => bad.scope.wan += 1,
            6 => bad.scope.group.push('x'),
            7 => bad.selected = Selection::Other,
            8 => bad.selected = Selection::Primary,
            9 => bad.now = 0,
            _ => bad.exclusive = false,
        }
        assert!(matches!(reconcile(&lease, &bad, true), Action::Suspend(_)));
    }
}

#[test]
fn cannot_renew_on_failed_probe_or_at_expiry() {
    for expired in [true, false] {
        let (mut c, mut lease, mut live, _) = active();
        let initial = lease.clone();
        if expired {
            live.now = lease.expires;
        }
        c.verify(&mut lease, &live, expired).unwrap();
        assert_eq!(lease, initial);
        assert_eq!(c.phase, Phase::Restoring);
        assert_eq!(c.restored(&lease, &live), Err(Fault::Reset));
        assert_eq!(c.phase, Phase::Suspended);
    }
}

#[test]
fn fresh_rounds_hold_and_sliding_switch_limit() {
    let (mut c, lease, mut live, mut proof) = active();
    for (time, ok) in [
        (499, true),
        (500, true),
        (1500, false),
        (1600, true),
        (2599, true),
    ] {
        c.primary_round(time, [ok, true, false]).unwrap();
        assert_eq!(c.phase, Phase::Active);
    }
    c.primary_round(2600, [true; 3]).unwrap();
    assert_eq!(c.phase, Phase::Restoring);
    live.selected = Selection::Automatic;
    live.owner = None;
    live.now = 2700;
    c.restored(&lease, &live).unwrap();
    proof.started = 2700;
    assert_eq!(c.prepare(8, &proof, &live), Err(Fault::Limit));
    live.now = 10100;
    assert!(c.prepare(8, &proof, &live).is_ok());
}

#[test]
fn bounded_atomic_record_and_single_owner() {
    let (_, lease, _, _) = active();
    let dir = std::env::temp_dir().join(format!("orbit-record-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("lease");
    let lock = journal::lock(&dir.join("owner")).unwrap();
    assert!(journal::lock(&dir.join("owner")).is_err());
    journal::save(&path, &lease).unwrap();
    journal::save(&path, &lease).unwrap();
    std::fs::write(dir.join("lease.tmp"), b"{").unwrap();
    assert_eq!(journal::load(&path).unwrap(), lease);
    for bad in [vec![b' '; 1025], b"{".to_vec()] {
        std::fs::write(&path, bad).unwrap();
        assert!(journal::load(&path).is_err());
    }
    let mut invalid = lease;
    invalid.version += 1;
    assert!(journal::save(&path, &invalid).is_err());
    drop(lock);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn expired_lease_stops_even_during_a_failed_primary_round() {
    let (mut c, lease, _, _) = active();
    c.primary_round(lease.expires, [false; 3]).unwrap();
    assert_eq!(c.phase(), Phase::Restoring);
}
