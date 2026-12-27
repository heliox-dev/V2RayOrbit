# Verification record · 0.1.0-alpha.1

The local test host was Windows x86-64 with Rust 1.101.0, GNU tools and OpenSSL 3. Cargo.lock pins the dependency graph. This is a development record. It does not certify performance on a router.

| Area | Result |
| --- | --- |
| Rust formatting and Clippy with warnings denied | Passed |
| Monitor unit suite | 27 passed, including enumeration of 729 single-round combinations |
| Trial policy | 5 passed, including manual takeover and ambiguous acknowledgements |
| SDK staging tests | 3 passed, including rejection of incompatible headers and existing destinations |
| Xray Windows x86-64 26.11.9 | 20 monitor scenarios and 3 reversible trials passed |
| Xray Windows x86-64 26.12.22 | 20 monitor scenarios and 3 reversible trials passed |
| Static release builds | aarch64-unknown-linux-musl, armv7-unknown-linux-musleabihf, x86_64-unknown-linux-musl |
| SDK staging | Three locally built binaries accepted in independent package directories |
| OpenWrt scripts | Bash POSIX syntax checks and RPC method listing passed |

## Reproduction and limits

The local Phase 2 checks used a fresh Cargo target directory and ran the external lab explicitly before the ordinary suite. The latter reports one ignored integration test by design. See the [reproduction commands](../AGENTS.md#verification). The Linux build and staging rows describe earlier builds. The linked GitHub runs predate the Phase 2 changes.

The [initial Linux workflow](https://github.com/heliox-dev/V2RayOrbit/commit/b0096e0bd1c16ae73fb1bc1051fa95aed28979e1) passed all six jobs with 19 scenarios. The Rust suite preserves these and adds a regression test that sets a manual selection with Xray's own CLI and checks that the monitor returns `override_present`.

The [system test](../tests/xray_lab.rs) generates isolated loopback fixtures. Each Xray freedom outbound redirects traffic to a different local TLS responder. The same three reserved DNS names are presented to both paths. The lab checks status handling, failure on the current path, confirmation with a third target, unavailable API, missing or mismatched bindings, manual lock, wrong CA, redirects, failures on both paths, deadlines, request budget, cancellation after a network generation change and invalidation on a configuration edit. It also checks native Observatory data and leaves the Xray file unchanged.

The native observer receives a certificate it does not trust on purpose. The monitor separately trusts only the lab CA. This verifies that native hints are descriptive. A local test cannot reproduce carrier-level filtering, national outages, specific server transports or real endpoint independence.

The two upstream Windows ZIP digests were checked before extraction.

| Xray | SHA-256 |
| --- | --- |
| 26.11.9 | 1262522266337b824f07beb8e1375786b437683b3890105469088f8e17e0a69d |
| 26.12.22 | 911102b2e68f91e38c44a54081657c25c586a1f4119a809b68e24c2e382a369d |

Linux binaries were cross-compiled and checked for expected ELF machine and lack of an interpreter. The initial workflow ran the Linux x86-64 lab, built all three Linux targets and exercised SDK staging. Actual OpenWrt SDK package compilation, device installation and procd and rpcd runtime behavior remain unverified. No physical router, Iranian access line or 24-hour resource benchmark was available. No relative performance or compatibility guarantee follows from these checks.

## Phase 2 trial

The [Rust migration workflow](https://github.com/heliox-dev/V2RayOrbit/commit/cf04cd06c3aede73de8e3d2ee321791976178b5a) passed all six jobs on main before the trial was added. Run the same Cargo lab command in the README on this branch to exercise three additional cases.

1. A fresh confirmation permits one temporary override. A new HTTPS connection through the balanced inbound must reach the spare and return 204. A second connection after reset must reach the original responder.
2. The spare starts redirecting after confirmation. The trial fails verification and restores automatic selection.
3. An operator selects a target after confirmation. The controller leaves it untouched and sends no request through the spare.

The lab owns a private balancer with deterministic fallback. Each trial consumes a new decision. The controller checks WAN generation, configuration and expiry and reads the override before resetting it. The API does not provide an atomic compare-and-set. Concurrent writers, process crashes and recovery after an unreachable API remain open problems. Never attach the test writer to a shared instance. The installed monitor has no trial command.

## Evidence still needed

Use the [OpenWrt lifecycle and hardware plan](phases/04-openwrt.md) and [network validation protocol](phases/06-validation.md) for future runs. Report the exact commit, platform and test environment with each result. Keep untested combinations visible.
