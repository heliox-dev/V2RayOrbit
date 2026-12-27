# Supervised recovery lab

[Phase 3 plan](phases/03-recovery.md) · [Measured outcomes](verification.md#phase-3-recovery) · [Roadmap](roadmap.md)

This experiment owns its Xray child, the only management channel, a dedicated group and two local SOCKS proxies. It cannot attach to an installed service. The monitor still offers only `check`, `once` and `watch`. Never use the lab with a shared Xray instance.

## Run on a development host

Use the [normal lab prerequisites](../README.md#reproduce-the-local-lab). Run each pinned core separately. The usual ignored suite includes both the reversible trials and supervised recovery. To run just recovery, set `XRAY_BIN` to an absolute path and run the following command.

```sh
cargo test --locked --test xray_lab -- --ignored --exact supervised_recovery --nocapture
```

The [fixture](../tests/support/recovery/mod.rs) uses a deny-by-default outbound. The only approved members are two explicit SOCKS paths. Each proxy leads to its own local TLS responder through a fixed redirect. The group has an explicit primary fallback. Topology checks reject missing fallback, direct, management, unknown and unexpected proxy tags. The test compares responder counts, native CLI selection and RPC readback. A response from the wrong path cannot verify a change.

## Run with procd in a disposable guest

Build a Linux musl test harness and monitor with the same locked tree. For example, on an x86-64 Linux host with the musl Rust target and musl C compiler installed, run the following commands.

```sh
cargo build --locked --release --target x86_64-unknown-linux-musl --bin v2rayorbit
cargo test --locked --release --target x86_64-unknown-linux-musl --test xray_lab --no-run
```

Use the test executable path printed by Cargo. Stage a temporary private directory containing that executable as `lab`, the target's release `v2rayorbit` as `monitor` and the matching official Linux Xray as `xray`. If the guest lacks OpenSSL, generate throwaway certificates on the host in this staging directory. Never reuse a real key.

```sh
umask 077
mkdir certs
openssl req -new -x509 -nodes -days 1 -newkey rsa:2048 -subj /CN=local \
  -keyout ca.key -out certs/ca.pem -addext basicConstraints=critical,CA:TRUE
openssl req -new -nodes -newkey rsa:2048 -subj /CN=leaf \
  -keyout certs/leaf.key -out leaf.csr
printf '%s\n' 'subjectAltName=DNS:a.example.test,DNS:b.example.test,DNS:c.example.test' \
  'basicConstraints=critical,CA:FALSE' 'extendedKeyUsage=serverAuth' > extensions
openssl x509 -req -in leaf.csr -CA certs/ca.pem -CAkey ca.key -CAcreateserial \
  -out certs/leaf.pem -days 1 -extfile extensions
tar -cf payload.tar lab monitor xray certs/ca.pem certs/leaf.pem certs/leaf.key
```

Boot a disposable x86-64 OpenWrt combined ext4 image in snapshot mode. The test needs loopback only. Attach the uncompressed payload tar as a second raw disk. Use a serial console and no host port forwards.

```sh
qemu-system-x86_64 -machine pc,accel=tcg -cpu max -smp 2 -m 768 \
  -nic none -display none -monitor none -serial stdio -no-reboot \
  -drive file=openwrt.img,format=raw,snapshot=on,if=ide,index=0 \
  -drive file=payload.tar,format=raw,snapshot=on,if=ide,index=1
```

In this disposable guest only, confirm the second disk is the payload and the clock is within the certificate validity period. Use a private directory on tmpfs.

```sh
umask 077
mkdir -m 700 /tmp/orbit-test
cd /tmp/orbit-test
tar -xf /dev/sdb
chmod 700 lab monitor xray
export XRAY_BIN="$PWD/xray" ORBIT_TEST_MONITOR="$PWD/monitor"
export ORBIT_TEST_CERTS="$PWD/certs" ORBIT_TEST_PROCD=1
./lab --ignored --exact supervised_recovery --nocapture
```

The [test supervisor](../tests/support/recovery/supervisor.rs) registers a temporary guard instance with procd over local ubus. It checks the running PID before and after the forced guard crash. Host runs use a separate child process in place of procd. The controller and guard execute the same [worker code](../tests/support/recovery/worker.rs) on both systems. No init script is installed. Power off the guest after the run and discard the snapshots, staged certificates and payload.

## Ownership and timing

1. A fresh `once` child must confirm the spare. The supervisor owns the original monitor and core bytes, WAN generation, child handle, monotonic clock and exclusive writer. It serializes requests from the two workers. Its live ownership token survives worker loss but disappears if the supervisor itself is lost.
2. The controller takes a nonblocking file lock and saves a [versioned record](../src/recovery/journal.rs) of at most 1,024 bytes using same-directory atomic replacement. Fields cover lease ID, boot and child generation, configuration and WAN generation, group, baseline, target, issue time and expiry. Linux uses a boot-scoped identifier. Windows scopes the lab to the fixture process lifetime. No destination, credential or key belongs in this record.
3. Before dispatch, the owner requires the matching guard acknowledgement, both worker locks, an unexpired decision and lease, unchanged inputs, no freeze and an automatic selection. Only one switch can be issued in a fixture session. The [policy](../src/recovery.rs) also limits switches in a sliding window. The test settings allow one per 60 seconds with a 300 ms hold. Each fault case starts a separate session.
4. Only an owned spare with a new verified HTTPS 204 can extend the three-second lease. The policy caps leases at 30 seconds. A failed spare probe requests restoration immediately. Normal return requires two fresh primary rounds with a majority of three verified targets after the hold. The qualifying rounds must be at least one second and less than ten seconds apart. A failed round clears the streak.
5. The guard checks the journal again after live observation. It can clear only the same owned target and generation. It retries an unavailable observation three times with 50, 100 and 200 ms backoff. It publishes a separate `guard-result` even after controller death. An ambiguous reset, unknown selection, changed identity or damaged record requires operator reconciliation. Restarting a worker cannot authorize a switch from a saved report.

## Freeze, stop and rollback

The `Freeze` case demonstrates the stop procedure. In the private active case directory, create the `freeze` file to block a new switch and request an owned reset. Leave the guard and fixture owner running. Check `guard-result`, read the native selection and open a fresh group connection before stopping the guard. Automatic selection can still reach an unhealthy primary. Existing TCP sessions do not migrate.

If ownership is uncertain, keep switching suspended. Never reset by tag alone. The fixture records the result and the next request before the test operator removes a surviving override. For an interrupted run, stop the disposable guest or verify that the private child exited. Return to the read-only monitor. Neither worker can guarantee recovery without the live owner, and an external same-tag write cannot be identified through Xray alone. Persistent deployment remains disabled.
