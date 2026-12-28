# Verification record

## PW1.2 and PW1.3 node management

Commit `3fbe9d0` on base `e80a88d` passed 71 Windows x64 Rust tests, formatting, Clippy, Actionlint and the existing monitor configuration check. Two external lab tests were skipped locally. The [store tests](../examples/nodes/store_tests.rs) cover selected-node replacement, rollback, duplicate IDs, wrong passwords, altered and truncated files, stale partial writes and competing lock acquisition. A separate CLI run imported the original version 1 fixture, added, edited, selected and deleted nodes, exercised rollback and purge and checked that credentials and addresses did not appear in output. The selected Trojan and VLESS profiles passed Xray 26.12.22 and 26.11.9 respectively.

The x86-64 musl release example was 590,224 bytes. In two disposable QEMU guests both selected profiles passed Xray test mode. Both guests rejected a vault changed to 0644, accepted 0600 after restoration and recovered the original selection by rollback. The two-node vault with one undo record was 557 bytes. Sampled process high-water memory during list was 512 KiB on OpenWrt 24.10.5 with Xray 25.1.30 and 580 KiB on 25.12.1 with Xray 26.11.9. These measurements exclude the separate Xray process. The initial sampling script used an unsupported fractional sleep. Both guest runs were repeated without it.

No physical router, live server or traffic routing was tested. PW2 owns process management and the first end-to-end forwarding test. See [the CLI guide](passwall.md#pw12-private-node-store) for input handling, rollback and storage limitations.

## PW1.1 Offline node validation

On Windows x64, commit `d3003f3` on base `3e225f4` passed formatting, Clippy with warnings denied, 68 Rust tests, Actionlint and the existing monitor example check. Two external lab tests were skipped. The [new example](passwall.md#pw11-offline-catalog) reported entry 2 when the backup was selected and rejected duplicate IDs without echoing the catalog.

The initial nested VLESS and Trojan settings passed Xray 26.11.9 but failed on 26.12.22, which removed the nested formats. Both cores accepted both flat TCP/TLS configurations via `run -test`. The inputs used synthetic credentials and reserved names. No network session, user traffic, router installation or firewall changes were tested. Next is PW1.2 private storage and editing.

## Phase 7.2 inventory and provenance

The [inventory tool](../examples/preview/inventory.rs) at `8cd90a7` resolved 136 distinct crates for all 19 hosted base targets from a clean checkout of `e26203b`. Rust and Cargo 1.101.0 produced the local inventory, target map and notices. This includes build and test dependencies. The inventory uses the base platform names from the [cross-build definitions](../release/targets.py). The six compiler overrides remain documented in [cross.py](../release/cross.py).

Local checks passed for formatting, Clippy, 65 Rust tests, five packaging tests, Actionlint, version parity and the example configuration. The inventory test rejects missing and duplicate targets. The updated workflow generates a separate evidence archive and tests the scanned ARM64 ZIP on Windows ARM64. A separate job can attest the two checksum manifests without a checkout or release permissions. The [first hosted preview](#phase-72-hosted-preview) has no attestation. Require a new successful run and [verify its bundle](preview.md#signed-manifests) against the exact source commit.

In six new disposable overlays on the same OpenWrt versions and CPU models, the [replacement test](package-lab.md#upgrade-from-a-previous-lab-revision) passed using the local Phase 4 alpha.1 fixtures and the downloaded alpha.2 packages. Checked the enabled upgrade, downgrade to the fixture, disabled upgrade, preservation of edited settings, process replacement, installed version, configuration and removal. The fixtures are local lab builds. No historical Windows download was used.

Two setup attempts failed. The old status hook lacked the later oversized-snapshot guard, so the current clean-install assertion failed on the old fixture. The second setup changed the enabled flag directly without notifying procd and timed out waiting for the monitor to stop after downgrade. The final setup checked the fixture's normal status, committed the enabled setting via UCI and ran `reload_config` before replacement. The replacement and removal tests and both packages were unchanged. The separate clean-install and reboot results below still apply to alpha.2.

## Phase 7.2 hosted preview

On 2026-12-27 the push to `build/phase7-preview` built monitor-only `0.1.0-alpha.2` at [e26203b](https://github.com/heliox-dev/V2RayOrbit/commit/e26203b95f6549d0a48dd56af164a54a8c16dc2f). [Test and build](https://github.com/heliox-dev/V2RayOrbit/actions/runs/52136205402), [LuCI status](https://github.com/heliox-dev/V2RayOrbit/actions/runs/52136205404) and the [package workflow](https://github.com/heliox-dev/V2RayOrbit/actions/runs/52136205586) passed. The package workflow completed 23 jobs on the first attempt and skipped publication. No tag, release or deployment was created.

| Hosted check | Evidence |
| --- | --- |
| OpenWrt | All 16 static Linux baselines passed the example check before and after stripping. x64 ran natively and 15 ran under QEMU. The build used Rust nightly 2026-12-15 and the [pinned toolchains](../release/targets.py). |
| Windows | Windows Server 2022 runners built MSVC x64 (PE 0x8664), x86 (0x014c) and ARM64 (0xaa64). x64 and x86 passed version and configuration checks. ARM64 was inspected and scanned without execution. |
| [ClamAV](https://github.com/heliox-dev/V2RayOrbit/actions/runs/52136205586/job/161216060502) | Engine 1.5.5 reported 91 files scanned and zero infected before upload. |
| [Microsoft Defender](https://github.com/heliox-dev/V2RayOrbit/actions/runs/52136205586/job/161216885361) | Intelligence 1.467.201.0 passed all three executables before upload, then the three final ZIPs and extracted executables. Each executable retained its original digest. |

Downloaded all 19 binary artifacts and the [combined archive](https://github.com/heliox-dev/V2RayOrbit/actions/runs/52136205586/artifacts/17986582505) and compared their SHA-256 digests with GitHub's artifact metadata for this commit and run. GitHub lists 2027-01-03 as the expiry date. The [full verifier](preview.md#full-matrix) passed on the extracted archive. An independent check confirmed all 90 manifest entries. Removing the x86_64 APK or altering a copy caused rejection.

| File | SHA-256 |
| --- | --- |
| GitHub artifact `release-files.zip` | `bf56f09e39cefa0a054760e0f6d11188f62ca8fc5a59b8691659875426074c92` |
| Enclosed `SHA256SUMS.txt` | `8d04c40b8b9eb6536d50e9c08ebacd18ec9599ec37c0a28553ea3f737d4d41b3` |
| Separate local source archive from `git archive` at `e26203b` | `2d24834fda9f0cfd7d99e37e27c0fa3717d827c2552af0a887de651a473f4795` |

Post-download checks used the actual hosted packages.

- Compared all 49 IPK control and data archives with the recipe, including hooks, file modes and owners. Verified and extracted all 37 APKs with apk-tools 3.0.5 in a disposable Linux guest. Checked file contents, modes and the three package records. Every packaged executable matched its corresponding binary artifact.
- Checked the exact file list and contents of all three Windows ZIPs. Local Defender reported no threats in the downloads or extracted files. The extracted x64 and x86 programs both reported `0.1.0-alpha.2` and accepted the example.
- Six fresh OpenWrt guests passed installation, permissions, installed configuration, disabled startup, rpcd status after reboot and removal. Tested `x86_64`, `aarch64_generic` and `arm_cortex-a15_neon-vfpv4` on 24.10.5 with Xray 25.1.30 and 25.12.1 with Xray 26.11.9.

The packages are unsigned. The workflow and digests identify the tested files. See [subsequent inventory and replacement checks](#phase-72-inventory-and-provenance) for updated evidence. The guest runs cover three architectures. Physical hardware and Windows ARM64 execution remain unverified for this run. Keep the release decision separate.

## Phase 7.2 preview

Local run on 2026-12-27. The [four-target preview](preview.md) contains the monitor at clean commit `3fd0fca58002b0d09b6612f26b796e2f07eb123d`. The [verification tooling](../examples/preview/main.rs) was added in `0d1c192` and the [guest readiness check](../tests/support/service.rs) in `48029a2`. Neither changed the monitor source. No push, hosted workflow, tag, public release or physical deployment occurred.

| Target | Build and observation |
| --- | --- |
| Windows x64 | Rust and Cargo 1.101.0, GNU GCC 16.2.0. PE machine 0x8664. Ran the version and example checks from the extracted ZIP. |
| x86_64 | x86-64 QEMU guests. Passed IPK and APK checks on the first reboot runs. |
| aarch64_generic | ARMv8 QEMU guests. Passed IPK and APK checks after repeating the APK reboot test. |
| arm_cortex-a15_neon-vfpv4 | ARMv7 hard-float QEMU guests. Passed IPK and APK checks after repeating both reboot tests. |

Built Linux musl binaries with Zig 0.14.1 as the C cross-compiler and rust-lld. The OpenWrt 25.12.1 SDK supplied apk-tools 3.0.5. Compared the extracted IPK and APK `etc` and `usr` trees byte for byte for each CPU. Verified final archive hashes in each guest and the installed monitor digest against the local build. The six checks used 24.10.5 with Xray 25.1.30 and 25.12.1 with Xray 26.11.9. Each passed installation, mode checks, configuration validation, disabled startup, status discovery, reboot and removal.

The initial driver tried to use `stat`, which was absent on the guest images. Repeated the permission checks with BusyBox `ls`. Three ARM reboot runs initially failed with `ubus ... Command failed: Not found` after the serial console became available. The updated guest test waits up to 60 seconds for rpcd to register the exact object, then checks that the monitor remains stopped and the status response is correct. All three passed in fresh guests with unchanged packages.

The clean monitor checkout passed 61 Rust tests. The tooling branch passed 64, plus formatting, Clippy with warnings denied, five packaging tests, three apk-tools fixtures and Actionlint 1.7.12. An isolated Linux packaging run with placeholder binary headers exercised all 86 package names and three ZIPs across nine feed indexes. The full verifier passed on these fixtures. No other CPU executions are claimed.

The local bundle includes 133 resolved crates with target lists, license notices, the source archive, a target table, notes and 15 SHA-256 entries. Unpacked it in a new directory and verified every digest independently. Removing the ARMv7 APK and then altering a copy each caused rejection. The full check also rejected the smaller preview. Local Defender scans reported no threats for the preview and extracted files.

| Local file | SHA-256 |
| --- | --- |
| `V2RayOrbit-0.1.0-alpha.2-preview-3fd0fca.zip` | `c5d4156c5af3d627330b6522ec8727373d7065d1451aef7a8d81c2e0cbed9ef8` |
| `SHA256SUMS.txt` inside the bundle | `d64a4531421fbba11332adbd004b9d446950c834011b14ffc72fdb74223a66b2` |

See the subsequent [hosted preview](#phase-72-hosted-preview) for full builds and scans. Use disposable guest snapshots for rollback in the meantime.

## Phase 7 candidate

Local run on 2026-12-27 for [the monitor-only candidate](releases.md#phase-7-candidate) at `10e042dc382ce2ccb94097f6c6e3350ed0d4671c`. The Phase 5 base was `88277be`. Commit `1b11c4b` integrated the reviewed files, and `6cb3b6e` merged main at `5f66c46`. Both integration trees matched the reviewed tree `1f38da12980dc3c5a02271184cfcc2c223724458`. The only Cargo.lock change was the application version.

| Environment | Result |
| --- | --- |
| Windows x86-64, Rust and Cargo 1.101.0, GNU toolchain | Formatting, Clippy with warnings denied, 61 ordinary Rust tests and the example configuration passed. Both ignored lab tests passed separately on Xray 26.11.9 and 26.12.22. |
| Windows x64 release profile | PE machine 0x8664. Ran the locally built monitor. The [candidate check](../examples/release_check.rs) accepted alpha.2, rejected the old tag and rejected a locally compiled alpha.1 binary even with the new tag. |
| Release workflow | Actionlint 1.7.12 and five Python packaging tests passed. Replayed the read-only version step in Git Bash with local paths and Python 3.14. Branch and matching tag passed. A stale tag stopped the step. No hosted job ran. |
| QEMU x86-64, OpenWrt 24.10.5 and 25.12.1 | `opkg compare-versions` and `apk version -t` confirmed the [prerelease order](releases.md#phase-7-candidate) in both directions at the final boundary. No alpha.2 APK was installed. |
| QEMU x86-64, OpenWrt 24.10.5 r29087-d9c5716d1d, Xray 25.1.30-r1 | Built a local x86_64 musl monitor with rust-lld and Zig 0.14.1, staged it and used the release packager to make an unsigned IPK. Checked hook syntax, the rpcd method list, guest archive digests and the installed alpha.2 executable digest. |

Installed `0.1.0~alpha2-1` in a fresh guest, removed it, installed the earlier lab IPK `0.1.0~alpha1-1`, changed the UCI interface and upgraded to alpha.2. Each install returned the expected binary version, validated the installed JSON and left the monitor disabled with no running process. The init and rpcd files were executable. The upgrade preserved the modified setting and wrote the new default to `/etc/config/v2rayorbit-opkg`. Final removal kept the changed conffile.

The local IPK SHA-256 was `113745c0e6ccbc9f3bcf1ccf89aec39d106340d06446787202ee86ae3df0627c`. Its binary SHA-256 was `c36aaae3688f160eead8caee69d2894927d74ffc136f6da98887a2cf247a05ce`. These identify disposable lab inputs. No downloadable release was created.

The [full preview](phases/07-release.md#p72-build-and-verify-a-preview) still needs the pinned release builders, complete asset and archive checks, malware scans, APK and other CPU tests, and rollback evidence for every claimed target. Phase 6 and physical hardware results are pending. No operator control or LuCI package was included in these checks.

## Earlier builds · 0.1.0-alpha.1

See the [combined Phase 1–5 review](audit.md) and [raw comparison](audit-results.json) for the previous baseline. The table and sections below are historical records of earlier builds. The earlier guest matrix has not been repeated in full on this revision.

The [Phase 2](#phase-2-trial), [Phase 3](#phase-3-recovery) and [Phase 4](#phase-4-packages) runs used Windows x86-64, Rust 1.101.0, GNU tools, OpenSSL 3.5.7 and the locked dependencies. Phases 3 and 4 also ran in emulated OpenWrt guests. This is a development record. It does not certify performance on a router.

| Area | Result |
| --- | --- |
| Rust formatting and Clippy with warnings denied | Passed |
| Monitor unit suite | 27 passed, including enumeration of 729 single-round combinations |
| Trial policy | 10 passed, including expiry, takeover, reconciliation and cancellation |
| Recovery policy and journal | 7 passed, including stale acknowledgements, hold time and ownership conflicts |
| SDK staging tests | 5 passed, including ARM EABI5, float ABI, recipe version and existing destinations |
| Xray Windows x86-64 26.11.9 | 20 monitor, 28 trial and 25 recovery cases passed |
| Xray Windows x86-64 26.12.22 | 20 monitor, 28 trial and 25 recovery cases passed |
| OpenWrt 24.10.5 x86-64 under QEMU, Xray 26.12.22 | 25 recovery cases passed with procd |
| Static release builds | aarch64-unknown-linux-musl, armv7-unknown-linux-musleabihf, x86_64-unknown-linux-musl |
| SDK and release packages | IPK and APK builds for x86-64, AArch64 and ARMv7 hard-float on 24.10.5 and 25.12.1 |
| OpenWrt scripts | POSIX syntax checks and RPC method listing passed |
| Package lifecycle | Twelve disposable guests passed install, boot, service, autostart, replace and remove |
| Resource day runs | 22 instruction-counted 24-hour guests completed with no OOM or monitor restart |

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

Linux binaries were cross-compiled and checked for expected ELF machine and lack of an interpreter. The initial workflow ran the Linux x86-64 lab, built all three Linux targets and exercised SDK staging. [Phase 4](#phase-4-packages) compiled those binaries with the matching OpenWrt SDKs and exercised the packaged service in disposable guests. No physical router or Iranian access line was available. The 24-hour figures use an instruction-counted virtual clock and cannot replace a measurement on a router. No relative performance or compatibility guarantee follows from these checks.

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

## Phase 4 packages

Local run on 2026-12-27 on the uncommitted `phase4/openwrt-packages` tree, merging `5f66c464ef3b10727d134241c530514583dbd84a` from main onto `6971b77`. Formatting, Clippy with warnings denied on Windows and on `x86_64-unknown-linux-musl`, all 49 ordinary tests, five release-packager tests, sample configuration validation and Git whitespace checks passed. Both Windows cores again passed the ignored monitor, trial and recovery suite. The installed monitor remains read-only.

The [package lab](package-lab.md) used QEMU 11.2.0. Lifecycle guests for x86-64 used WHPX. ARM guests and every resource run used TCG. Official images and SDKs were checked against the published SHA-256 sums.

| Input | SHA-256 |
| --- | --- |
| openwrt-24.10.5-x86-64-generic-ext4-combined.img.gz | 5b854a7a2909a0b21887ba9be773b0964eb28fef81d6b8399d32a0f270a5d8ff |
| openwrt-24.10.5-armsr-armv8-generic-ext4-combined-efi.img.gz | 3eadf606e6697fb25f3d94e218d7dd70b2b1056895f68f3080307bf92bd97729 |
| openwrt-24.10.5-armsr-armv7-generic-ext4-combined-efi.img.gz | 43fd4cdc9f94ea91bb78fd65177e707e303ed3eba38456c97dc7049109e65165 |
| openwrt-25.12.1-x86-64-generic-ext4-combined.img.gz | abf689b487cf994c42020bd8b94d23b58af0f8f0606f6cae6979e95a6cf6605b |
| openwrt-25.12.1-armsr-armv8-generic-ext4-combined-efi.img.gz | 43e04e13c03b191f666a64bf4a601fa7645bc7aacaca3a580b1b6f5394c74de3 |
| openwrt-25.12.1-armsr-armv7-generic-ext4-combined-efi.img.gz | 2bbe4d2c26c4035a50eccd61a23e0625dd4d8913c301e9793a4c2ead863a3b41 |
| openwrt-sdk-24.10.5-x86-64_gcc-13.3.0_musl.Linux-x86_64.tar.zst | d3e8ea62fc1c12f93a9c808c2ef4c01b6e149ee240bcd5a74d15bebcbc385bdd |
| openwrt-sdk-24.10.5-armsr-armv8_gcc-13.3.0_musl.Linux-x86_64.tar.zst | 62871a2598677081555a127c89a9d2fcb8ef8b42bd1f989104365be4f79c32b1 |
| openwrt-sdk-24.10.5-armsr-armv7_gcc-13.3.0_musl_eabi.Linux-x86_64.tar.zst | f978816eaae1368c22921b8aac579bb22c5ba63cd7905bf8227a652f9928c83b |
| openwrt-sdk-25.12.1-x86-64_gcc-14.3.0_musl.Linux-x86_64.tar.zst | 66ba9b8fecbd192c5c8080bc12c1617e09218397315aa38e571b09f5875b9bee |
| openwrt-sdk-25.12.1-armsr-armv8_gcc-14.3.0_musl.Linux-x86_64.tar.zst | 7107f74bf57c01be092ea4d952d3f6fac6eae1da97bdc564280b890488820b3d |
| openwrt-sdk-25.12.1-armsr-armv7_gcc-14.3.0_musl_eabi.Linux-x86_64.tar.zst | d7637ec5810f9fa522562d533aa65f8cd4215725530181e075c1172dc9984f83 |

| Binary | Bytes | SHA-256 | ELF |
| --- | ---: | --- | --- |
| x86_64-unknown-linux-musl | 3430848 | 8dfee5421ea4f3fd420cf5e5211201713f5d91ebd8540514dd6e529d42d5da8f | ELF64 LSB, machine 62, no interpreter |
| aarch64-unknown-linux-musl | 2889080 | 267905522636d37bef6fa7a3490042ea5daffd8e00f95642e381acf4d7981422 | ELF64 LSB, machine 183, no interpreter |
| armv7-unknown-linux-musleabihf | 2537900 | b648b62cc50b6afee03e10f957366bef9cf23ceb69f22a0e0737225f479fd784 | ELF32 LSB, machine 40, EABI5 hard-float, no interpreter |

24.10.5 guests reported revision r29087-d9c5716d1d and feed Xray 25.1.30. 25.12.1 guests reported revision r32768-b21cfa8f8c and feed Xray 26.11.9. Package architecture names were `x86_64`, `aarch64_generic` and `arm_cortex-a15_neon-vfpv4`. SDK packages used version `0.1.0~alpha1-r1` or `0.1.0_alpha1-r1`. Release packages used `0.1.0~alpha1-1` or `0.1.0_alpha1-r1`. Each archive kept the monitor, init script and rpcd plugin executable, left the UCI default disabled, and listed both configuration files as conffiles.

| Package | SHA-256 |
| --- | --- |
| 24.10.5 x86-64 SDK | 7944a37ced85ea26e1c5e9818e68f33c3705d2f6ddc88e08951b62ae19e31538 |
| 24.10.5 x86-64 release | d8307551540a607726f370b6f6ead8a656cfd5317eeae728d3a4c95013bb9813 |
| 24.10.5 AArch64 SDK | b67b1c918d221a41eeba030832cf20cfa355842ded2edf636d05e90ab32985c4 |
| 24.10.5 AArch64 release | e464f384fe65335e8b49dceb8b7a9856ff82cb719ef629f1e07892b6cba7fd77 |
| 24.10.5 ARMv7 SDK | c52951684dbe3843973003a2d8995822b79f7ac057bec124dbf6378d7f7ed75b |
| 24.10.5 ARMv7 release | 9c4e95c6e9aa0d15a13fedc38b8ec9285002949a24835583c8dbeba97a8b8707 |
| 25.12.1 x86-64 SDK | 2878ef72c33c7bec5aea869acac2d9597d78d0a8a3a052a12dc4f205e7960662 |
| 25.12.1 x86-64 release | 421905d4d1ea6bfaadf20a44db352777ac7a08ea2e7f840e0bd5617969f07459 |
| 25.12.1 AArch64 SDK | 74893e3fc6a15547378871051f6e9cd22a351db588afc6ed411a6969e286e054 |
| 25.12.1 AArch64 release | 03bb1003ea3675a8fb1c4b85d9f6249241c60bf73ef37b97b9a622d31f5b9386 |
| 25.12.1 ARMv7 SDK | 0330eaf986cceaa163236b25f26b8210e749d8f3e630841df7d9170c60855ddb |
| 25.12.1 ARMv7 release | 94296820b475d33e38306741659da2262dfc70cf2eba80c22f22f3806e0c84cb |

| Guest | SDK lifecycle | Release lifecycle |
| --- | --- | --- |
| 24.10.5 x86-64 | Pass | Pass |
| 24.10.5 armsr/armv8 | Pass | Pass |
| 24.10.5 armsr/armv7 | Pass | Pass |
| 25.12.1 x86-64 | Pass | Pass |
| 25.12.1 armsr/armv8 | Pass | Pass |
| 25.12.1 armsr/armv7 | Pass | Pass |

Each passing guest observed a disabled monitor after install and reboot, rejected an invalid configuration, suppressed proposals while WAN was down, kept a single process across start and restart, ignored an unrelated LAN event, cancelled confirmation after a WAN reconnect, recovered from a crash, reloaded after a configuration edit, started after reboot when enabled, preserved edited settings across upgrade and downgrade, and left no process or runtime directory after removal. rpcd returned `no_snapshot` before the first report and a bounded status afterwards. Neighbouring `/etc/config` and `/etc/xray` files stayed unchanged. The first ARMv7 SDK lifecycle timed out while the harness waited for Xray. After the wait was lengthened, the same packages passed.

The resource runs installed the SDK package, sampled once per guest minute for 1,440 minutes, sent one user request per minute through Xray, failed both paths for one hour, and reconnected WAN later in the day. CPU percentages refer to a virtual core of 500 million instructions per second. They omit cache misses and real memory latency.

| Guest | Profile | Monitor peak RSS | Monitor CPU | Lowest available | Requests | Restarts | OOM |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 24.10.5 x86-64 256 MiB | none | 0 KiB | 0.000% | 141636 KiB | 0 | 0 | 0 |
| 24.10.5 x86-64 256 MiB | eco | 3224 KiB | 0.058% | 140996 KiB | 1251 | 0 | 0 |
| 24.10.5 x86-64 256 MiB | balanced | 3268 KiB | 0.121% | 140416 KiB | 3556 | 0 | 0 |
| 24.10.5 x86-64 256 MiB | fast | 3296 KiB | 0.167% | 139528 KiB | 5000 | 0 | 0 |
| 24.10.5 AArch64 256 MiB | none | 0 KiB | 0.000% | 151380 KiB | 0 | 0 | 0 |
| 24.10.5 AArch64 256 MiB | eco | 2688 KiB | 0.052% | 150784 KiB | 1251 | 0 | 0 |
| 24.10.5 AArch64 256 MiB | balanced | 2688 KiB | 0.106% | 150440 KiB | 3556 | 0 | 0 |
| 24.10.5 AArch64 256 MiB | fast | 2688 KiB | 0.145% | 149280 KiB | 5000 | 0 | 0 |
| 24.10.5 AArch64 128 MiB | none | 0 KiB | 0.000% | 36420 KiB | 0 | 0 | 0 |
| 24.10.5 AArch64 128 MiB | fast | 2688 KiB | 0.145% | 37692 KiB | 5000 | 0 | 0 |
| 24.10.5 AArch64 512 MiB | none | 0 KiB | 0.000% | 406736 KiB | 0 | 0 | 0 |
| 24.10.5 AArch64 512 MiB | fast | 2688 KiB | 0.145% | 404908 KiB | 5000 | 0 | 0 |
| 24.10.5 ARMv7 256 MiB | none | 0 KiB | 0.000% | 175372 KiB | 0 | 0 | 0 |
| 24.10.5 ARMv7 256 MiB | fast | 2688 KiB | 0.345% | 175232 KiB | 5000 | 0 | 0 |
| 25.12.1 x86-64 256 MiB | none | 0 KiB | 0.000% | 136216 KiB | 0 | 0 | 0 |
| 25.12.1 x86-64 256 MiB | fast | 3220 KiB | 0.165% | 137888 KiB | 5000 | 0 | 0 |
| 25.12.1 AArch64 256 MiB | none | 0 KiB | 0.000% | 140304 KiB | 0 | 0 | 0 |
| 25.12.1 AArch64 256 MiB | eco | 2708 KiB | 0.053% | 140528 KiB | 1251 | 0 | 0 |
| 25.12.1 AArch64 256 MiB | balanced | 2708 KiB | 0.107% | 141308 KiB | 3556 | 0 | 0 |
| 25.12.1 AArch64 256 MiB | fast | 2708 KiB | 0.146% | 140612 KiB | 5000 | 0 | 0 |
| 25.12.1 ARMv7 256 MiB | none | 0 KiB | 0.000% | 175820 KiB | 0 | 0 | 0 |
| 25.12.1 ARMv7 256 MiB | fast | 2696 KiB | 0.345% | 173076 KiB | 5000 | 0 | 0 |

On the 256 MiB AArch64 design target, fast mode stayed near 2.6 MiB peak RSS and 0.15 percent of one virtual core, inside the 20 MiB and 3 percent engineering targets. Fast mode used the default 5,000-request budget and then reported `budget_exhausted` for 683 of the 1,440 samples. Eco and balanced stayed inside the same budget. Every guest answered all 1,440 user requests. Flash footprint is the packaged monitor size above, plus the small service files.

MIPS and the other release-matrix architectures were not built with these SDKs or installed in a guest. Physical routers remain unverified. The installed monitor still cannot switch a path.

## Phase 5 LuCI

Local run on 2026-12-27 for [the view](../openwrt/luci-app-v2rayorbit/files/v2rayorbit.js) and [tests](../tests/luci/browser.cjs) at `96991a2d4479d9460aa3e5407babb5368e2b86ea` on `phase5/luci-status`, based on `6971b77`. The ongoing Phase 4 worktree was left separate. Reproduce the checks with the [LuCI guide](luci.md#reproduce-the-checks).

- Windows x86-64, Rust 1.101.0, fresh target directory. Formatting, Clippy with warnings denied, 17 policy, 29 monitor and 3 staging tests passed. The example validated. Both external tests passed separately on Xray 26.11.9 and 26.12.22. Hook syntax and the status-only method list passed.
- Chrome 159.0.8154.113, Node 26.7.0 and Playwright Core 1.66.1. All 12 serialized reasons, legacy reports, absent hints, null pairs, unknown votes, malformed data, unsupported schema and missing snapshots passed. The synthetic tag stayed out of rendered content and console logs. Browser storage stayed empty.
- A delayed RPC crossed the ten-second expiry with no duplicate poll. Rejections cleared the evidence and retries reached the 60-second cap. Hidden tabs, stale replies, page restoration, clock stalls, backwards time, lost permission, keyboard refresh and 200% CSS zoom passed. The workflow was exercised locally. No hosted CI result is claimed.

| QEMU x86-64 snapshot | Stock LuCI | SDK package installed and removed |
| --- | --- | --- |
| OpenWrt 24.10.5 r29087-d9c5716d1d | 25.340.26705~d88390b | `luci-app-v2rayorbit_1.0.0-r1_all.ipk` |
| OpenWrt 25.12.1 r32768-b21cfa8f8c | 26.075.80566~6efa8ae | `luci-app-v2rayorbit-1.0.0-r1.apk` |

Both guests used the existing Phase 4 alpha r2 monitor packages for compatibility. The separately staged x86-64 musl binary produced a version 1 `wan_down` report through the same status file. A synthetic confirmed report supplied the two-round screen check with the browser clock aligned to the fixture. The installed scripts and styles matched source hashes. Checked both pages at 1160 × 910, 320 × 680 and 1280 × 910 with 200% CSS zoom. No horizontal overflow at the narrow or zoomed sizes.

On each guest the [HTTP ACL test](../tests/luci/acl.sh) returned `-32002` for anonymous and unrelated authenticated sessions and `0` for the reader. Allow rpcd to finish reloading before querying it. A call immediately after install on 24.10.5 briefly returned object not found. After removal the menu, assets and ACL were gone, all three new HTTP sessions were denied, and the CLI and local ubus still reported `wan_down`. The stock login page can issue pre-authentication access errors. Authenticated status reads succeeded.

No physical router, control permission, operator mutation or hardware recovery was tested. P5.3 remains open. Browser fixtures demonstrate rendering and timing only.

## Evidence still needed

Use the [network validation protocol](phases/06-validation.md) for field runs, and repeat the [package lab](package-lab.md) on a physical router before claiming hardware support. Report the exact commit, platform and test environment with each result. Keep untested combinations visible.
