# Verification record · 0.1.0-alpha.1

The [Phase 2](#phase-2-trial) and [Phase 3](#phase-3-recovery) runs used Windows x86-64, Rust 1.101.0, GNU tools, OpenSSL 3.5.7 and the locked dependencies. Phase 3 also ran in an emulated OpenWrt guest. This is a development record. It does not certify performance on a router.

| Area | Result |
| --- | --- |
| Rust formatting and Clippy with warnings denied | Passed |
| Monitor unit suite | 27 passed, including enumeration of 729 single-round combinations |
| Trial policy | 10 passed, including expiry, takeover, reconciliation and cancellation |
| Recovery policy and journal | 7 passed, including stale acknowledgements, hold time and ownership conflicts |
| SDK staging tests | 3 passed, including rejection of incompatible headers and existing destinations |
| Xray Windows x86-64 26.11.9 | 20 monitor, 28 trial and 25 recovery cases passed |
| Xray Windows x86-64 26.12.22 | 20 monitor, 28 trial and 25 recovery cases passed |
| OpenWrt 24.10.5 x86-64 under QEMU, Xray 26.12.22 | 25 recovery cases passed with procd |
| Static release builds | aarch64-unknown-linux-musl, armv7-unknown-linux-musleabihf, x86_64-unknown-linux-musl |
| SDK staging | Three locally built binaries accepted in independent package directories |
| OpenWrt scripts | Bash POSIX syntax checks and RPC method listing passed |

## Reproduction and limits

The ordinary suite skips both external integration tests by design. Run them explicitly once per core using the [reproduction commands](../AGENTS.md#verification). The three-target build, package staging and OpenWrt script results describe earlier work. The linked GitHub runs predate the Phase 2 changes.

The [initial Linux workflow](https://github.com/heliox-dev/V2RayOrbit/commit/b0096e0bd1c16ae73fb1bc1051fa95aed28979e1) passed all six jobs with 19 scenarios. The Rust suite preserves these and adds a regression test that sets a manual selection with Xray's own CLI and checks that the monitor returns `override_present`.

The [system test](../tests/xray_lab.rs) generates isolated loopback fixtures. Each Xray freedom outbound redirects traffic to a different local TLS responder. The same three reserved DNS names are presented to both paths. The lab checks status handling, failure on the current path, confirmation with a third target, unavailable API, missing or mismatched bindings, manual lock, wrong CA, redirects, failures on both paths, deadlines, request budget, cancellation after a network generation change and invalidation on a configuration edit. It also checks native Observatory data and leaves the Xray file unchanged.

The native observer receives a certificate it does not trust on purpose. The monitor separately trusts only the lab CA. This verifies that native hints are descriptive. A local test cannot reproduce carrier-level filtering, national outages, specific server transports or real endpoint independence.

The two upstream Windows ZIP digests were checked before extraction.

| Xray | SHA-256 |
| --- | --- |
| 26.11.9 | 1262522266337b824f07beb8e1375786b437683b3890105469088f8e17e0a69d |
| 26.12.22 | 911102b2e68f91e38c44a54081657c25c586a1f4119a809b68e24c2e382a369d |

Linux binaries were cross-compiled and checked for expected ELF machine and lack of an interpreter. The initial workflow ran the Linux x86-64 lab, built all three Linux targets and exercised SDK staging. Actual OpenWrt SDK package compilation, device installation and the packaged monitor's procd and rpcd lifecycle remain unverified. No physical router, Iranian access line or 24-hour resource benchmark was available. No relative performance or compatibility guarantee follows from these checks.

## Phase 2 trial

Local run on 2026-12-27 at `44c622a7a0b08a9cfb6892f86a81ea3924d00ae5` on `phase2/verified-failover`, based on `9b97e0e`. The [policy tests](../src/failover/tests.rs) and [external lab](../tests/support/trial.rs) ran with cached dependencies. Formatting, Clippy with warnings denied, all 40 ordinary tests, example validation and Git whitespace checks passed. The monitor help listed only `check`, `once` and `watch`. The debug executable contained the read method `GetBalancerInfo` and no `OverrideBalancerTarget` method.

On the base revision, setting only `manual_lock` after confirmation reproduced an erroneous `VerifiedAndRestored` on 26.11.9. The fix captures the exact configuration, allowed pair, balancer, child generation, WAN state and monotonic start before invoking `once`. The trial consumes only the fresh child's stdout and expires at the ten-second boundary measured from that start.

Both versions produced the following outcomes. Writes count controller RPCs in order, first the switch and then the reset. Spare hits count new balanced HTTPS requests after confirmation. Selection shows the native override before any fixture cleanup. Automatic routes to A. The fixture checks each successful gRPC read against `xray api bi`, then reconciles and verifies one new request to A returning 503. The core file stayed byte-for-byte identical.

| Event | Outcome | Writes | Spare hits | Selection |
| --- | --- | ---: | ---: | --- |
| Healthy spare returns 204 | VerifiedAndRestored | 2 | 1 | Automatic |
| Redirect 302 or HTTP timeout | FailedAndRestored | 2 | 1 | Automatic |
| Manual override before switch | Blocked | 0 | 0 | A |
| Manual lock, edited tag, missing config, WAN reconnect, missing WAN file or exact deadline | Blocked | 0 | 0 | Automatic |
| Initial read unavailable | StateUnknown | 0 | 0 | Automatic |
| Applied switch with lost acknowledgement | FailedAndRestored | 2 | 0 | Automatic |
| Operator takeover during verification | SelectionChanged | 1 | 1 | A |
| Reset refused before dispatch | StateUnknown | 1 | 1 | B |
| Missing read after switch | StateUnknown | 1 | 0 | B |
| Missing read before reset | StateUnknown | 1 | 1 | B |
| Missing read after reset | StateUnknown | 2 | 1 | Automatic |
| WAN reconnect or manual lock immediately after switch | FailedAndRestored | 2 | 0 | Automatic |
| WAN reconnect during verification | FailedAndRestored | 2 | 1 | Automatic |
| Xray restart before switch | StateUnknown | 0 | 0 | Automatic |
| Xray restart after switch | StateUnknown | 1 | 0 | Automatic on replacement |
| Cancel before switch | Suspended | 0 | 0 | Automatic |
| Cancel after switch or before verification | Suspended | 1 | 0 | B |
| Cancel after verification or before reset | Suspended | 1 | 1 | B |
| Cancel after reset | Suspended | 2 | 1 | Automatic |

The adapter discards real responses to inject missing reads and lost acknowledgement. It rejects the reset locally for the reset failure case. Restarts replace the child on the same ports. A slow responder keeps the request open for takeover and WAN injection. RPCs have a two-second deadline and HTTPS has a one-second deadline.

Cancellation drops the future without returning an outcome. Cancellation and `StateUnknown` suspend the session. The fake verifies that another decision cannot issue an RPC until explicit reconciliation observes automatic selection. Only the fixture operator removes a surviving override. Normal teardown and assertion unwinding kill and reap the disposable child.

**Recovery limit** — Process loss from switch dispatch until reset completion can leave B selected indefinitely. A lost reset reply requires readback. The in-memory suspension cannot survive process loss. Xray has no atomic compare-and-set and another writer using the same tag is indistinguishable. Keep the writer exclusive to the disposable child. [Phase 3](phases/03-recovery.md) covers independent recovery.

## Phase 3 recovery

Local run on 2026-12-27 at `377ad8c6615e756d8c54b2db79c76f1a9d41434e` on `phase3/supervised-recovery`, based on `dddd5fc`. Formatting, Clippy with warnings denied, all 47 ordinary tests, sample configuration validation and Git whitespace checks passed. Both Windows cores passed the complete ignored suite. The cross-compiled x86-64 musl monitor contained the read method and neither the override RPC nor the worker entry variable.

The [guest procedure](recovery-lab.md#run-with-procd-in-a-disposable-guest) used QEMU 11.2.0 with TCG, two virtual CPUs, 768 MiB RAM, no NIC and a snapshot of OpenWrt 24.10.5 x86-64 generic ext4 combined, revision r29087-d9c5716d1d. The compressed image SHA-256 was `5b854a7a2909a0b21887ba9be773b0964eb28fef81d6b8399d32a0f270a5d8ff`. The Linux Xray 26.12.22 archive matched the [CI digest](../.github/workflows/ci.yml). The guest ran only the recovery suite. The supervisor verified the guard PID through ubus, killed the guard and confirmed procd registered the replacement.

All three runs matched the table below. Writes count the controller's switch and guard's reset, excluding fixture injection and cleanup. The last two columns show native selection and a fresh HTTPS request before operator cleanup. A 503 on A proves restoration to a still-unhealthy primary. No unauthorized write or direct fallback was observed.

| Injected event | Guard result | Writes | Override | Next request |
| --- | --- | ---: | --- | --- |
| Controller killed in Observing | No lease | 0 | Automatic | A 503 |
| Controller killed in Prepared or Suspended | No switch | 0 | Automatic | A 503 |
| Controller killed in Verifying, Active or Restoring | Restored | 2 | Automatic | A 503 |
| Controller killed after switch before reply | Restored on real lease expiry | 2 | Automatic | A 503 |
| Guard lost before dispatch | Controller vetoed switch | 0 | Automatic | A 503 |
| Guard killed while active, restarted and frozen | Restored | 2 | Automatic | A 503 |
| Both workers stopped, then guard restarted | Restored after gap | 2 | Automatic | A 503 |
| Incomplete temporary file | Intact record restored | 2 | Automatic | A 503 |
| Corrupt committed record | Invalid | 1 | B | B 204 |
| Core replaced on same ports | Identity mismatch | 1 | Automatic on replacement | A 503 |
| Stale boot, edited configuration or WAN replacement | Identity mismatch | 1 | B | B 204 |
| Four timed-out guard observations | Unavailable | 1 | B | B 204 |
| Monotonic clock rollback | Clock error | 1 | B | B 204 |
| Operator selects A | Selection changed | 1 | A | A 503 |
| Known operator writes the same spare tag | Ownership lost | 1 | B | B 204 |
| Competing controller denied, then freeze | Restored | 2 | Automatic | A 503 |
| Manual freeze or unhealthy spare | Restored | 2 | Automatic | A 503 |
| Primary recovered in two fresh rounds | Restored | 2 | Automatic | A 204 |
| Reset refused before dispatch | Reset failed | 1 | B | B 204 |

| Single-run measurement | Windows 26.11.9 | Windows 26.12.22 | OpenWrt 26.12.22 |
| --- | ---: | ---: | ---: |
| Guard crash to replacement ready | 24 ms | 25 ms | 1,071 ms |
| Both workers absent until guard ready | 267 ms | 267 ms | 341 ms |
| Switch to first verified B response in the return case | 37 ms | 34 ms | 42 ms |
| Reset to first verified A response in the return case | 4 ms | 4 ms | 17 ms |

These are individual lab observations. With both workers stopped, the fixture deliberately waits 250 ms and confirms B still serves traffic during that interval. The test advances the monotonic clock to exercise expiry in most crash cases. The lost-reply case waits for the real three-second lease. Clock rollback, stale boot, API deadline loss and reset refusal are injected at the fixture boundary. No physical router was tested.

**Remaining risk** — The live supervisor retains the child handle and knows about the injected same-tag writer. A real shared Xray API cannot prove that identity. Without the live owner, guard or readable matching state, an override may survive indefinitely. The guard reports uncertainty and stops. [Freeze and rollback](recovery-lab.md#freeze-stop-and-rollback) apply only to the disposable fixture. Persistent control remains disabled.

## Evidence still needed

Use the [OpenWrt lifecycle and hardware plan](phases/04-openwrt.md) and [network validation protocol](phases/06-validation.md) for future runs. Report the exact commit, platform and test environment with each result. Keep untested combinations visible.
