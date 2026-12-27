# Phase 1–5 integration review

Local run on 2026-12-27. The baseline `aa5433d` combines Phase 5 at `88277be` with the local Phase 4 packaging tree based on `6971b77`. The candidate is `3c9eb21` on `review/phases-1-5`. The installed program stays read-only. No deployment, tag or remote release was made.

## Findings and corrections

| Scope | Reproduced behavior or review finding | Change and test |
| --- | --- | --- |
| P1.1 | URL parsing accepted empty DNS labels. Multiple WAN lines could look like a valid generation. Input files had no size limit. | Validate DNS labels after URL normalization. Bound config, CA and WAN reads. Test malformed states, invalid hosts and the exact size boundary. Both clients use the same local CA snapshot. |
| P1.2 | A stalled Observatory delayed healthy decisions. Even a zero HTTP budget opened a local API connection. | Take optional hints only if ready before the decision. Verify zero connections at zero budget and test a silent listener with healthy local responders. Keep mandatory route checks and both rounds. |
| P1.3 | A failed rename could leave a temporary file. The status mode depended on umask. | Remove owned temporary files on failure and create snapshots with mode 0600 on Unix. Check the installed permissions and failure cleanup. |
| P2.3 | A foreign selection stopped a reset but the session remained open. A slow child restart could be classified as ordinary expiry. | Suspend on changed selection. Check child ownership before classifying a stale decision. Tests cover takeover, explicit reconciliation, restart plus expiry and zero new writes. |
| P3.3 | A failed primary round at lease expiry left the controller active until a later check. | Enter restoration immediately at expiry. Keep guard ownership verification mandatory. |
| P4.2 | The helper could read arbitrarily long snapshots. Start could retain a previous report and hotplug accepted fewer UCI booleans than init. | Cap the RPC read, invalidate the old snapshot on start, align enabled values and enforce directory permissions. Exercise a 9,000-byte fixture and the real procd lifecycle. |
| P5.1–2 | A one-request report could display a two-round proposal. Identical replies rebuilt the table. | Validate the minimum cost of evidence, round order, stop conditions and lock consistency. Browser tests reject contradictory reports and verify table reuse with independent expiry. |

## Resource and speed measurements

[Measured values and latency samples](audit-results.json) · [Test instructions](package-lab.md)

Both runs used QEMU x86-64, OpenWrt 24.10.5, 256 MiB, Xray 26.12.22 and local HTTPS responders. The Xray binary was supplied in a local test IPK. Release builds used stable Rust 1.101.0, locked dependencies and musl. Full link-time optimization replaces thin LTO. This trades additional build work for a smaller executable.

| Metric | Baseline | Candidate |
| --- | ---: | ---: |
| Monitor executable, bytes | 3,431,680 | 2,700,384 |
| Monitor IPK, bytes | 1,507,482 | 1,337,383 |
| Monitor peak RSS, KiB | 3,220 | 2,652 |
| Average share of one virtual core | 0.301% | 0.300% |
| Monitor requests | 836 | 836 |
| Answered test requests | 120/120 | 120/120 |
| OOM kills / restarts | 0 / 0 | 0 / 0 |
| Healthy median, ms | 3 | 3 |
| Healthy with silent Observatory, median ms | 801 | 3 |
| Confirmed failure median, ms | 1,016.5 | 1,015.5 |

The resource test used fast mode for 120 virtual minutes per build under instruction-counted TCG, including five minutes of shared outage and a WAN reconnect. The monitor figures exclude Xray. Xray peak RSS was 36,600 and 36,888 KiB respectively. The CPU difference is too small to establish an improvement. The lab records an HTTP response even for the intended 503 during the outage. The 120 responses do not imply 120 successful 204s.

Timing used a separate WHPX guest with ten alternating samples per build per scenario. The main measurable latency improvement was confined to a stalled optional service. Polling, the mandatory one-second separation, application startup and network throughput are distinct from these measurements. The two-round rule and probe budgets are unchanged.

## Test coverage and open gates

- Formatting, Windows and Linux release Clippy checks, 58 ordinary Rust tests, 5 Python package tests, sample validation, hook parsing and RPC method listing. The Windows-hosted Linux debug lint build hit a Zig C compilation error in ring. The same offline debug check passed outside the sandbox without source changes. The Linux release lint also passed with warnings denied.
- Host integration tests passed on Windows with Xray 26.11.9 and 26.12.22, including the silent Observatory, 28 trial cases and 25 recovery cases per core. All three Linux monitor binaries contain the read RPC name and exclude the override RPC name.
- Rust release executables rebuilt with matching SHA-256 on x86-64, AArch64 (2,313,048 bytes) and ARMv7 hard-float (2,092,884 bytes). Each executable was compared with the first candidate build on the same host.
- The x86-64 IPK passed clean install, disabled boot, service tests, autostart, upgrade, downgrade, disabled upgrade and removal in disposable OpenWrt. The upgrade fixture used a second package version with the same monitor. Edited settings survived. Physical flash and cross-version firmware migration remain untested.
- Chrome 159 passed the fixture suite. On OpenWrt 24.10.5 the prior SDK LuCI IPK was installed and the updated JS placed over its asset for the guest test. Anonymous and unrelated sessions were denied, a reader succeeded, and all three were denied after removal. Local status remained available. A fresh LuCI SDK package and a full 25.12 APK run remain open for this revision.
- Repeat on physical routers, including 24-hour resource measurements, real WAN faults and guard recovery. Repeat the ARM and second-firmware guest matrices before extending compatibility claims. No field or carrier test was performed.
- An unowned selection, lost supervision or failed cleanup can still require manual reconciliation. P5.3 freeze/resume and permanent switching remain disabled. The ten-second trial deadline still applies. The default 5,000-attempt budget cannot cover uninterrupted fast sampling for 24 hours.

Rollback by returning to the combined baseline in a separate checkout. On a disposable guest stop the service and restore the previously verified package and settings. Verify Xray and administrator access independently.
