# Verification record · 0.1.0-alpha.1

The local test host was Windows x86-64 with Rust 1.101.0, GNU tools and OpenSSL 3. Cargo.lock pins the dependency graph. This is a development record. It does not certify performance on a router.

| Area | Result |
| --- | --- |
| Rust formatting and Clippy with warnings denied | Passed |
| Rust unit suite | 27 passed, including enumeration of 729 single-round combinations |
| SDK staging tests | 3 passed, including rejection of incompatible headers and existing destinations |
| Xray Windows x86-64 26.11.9 | 20 loopback scenarios passed |
| Xray Windows x86-64 26.12.22 | 20 loopback scenarios passed |
| Static release builds | aarch64-unknown-linux-musl, armv7-unknown-linux-musleabihf, x86_64-unknown-linux-musl |
| SDK staging | Three locally built binaries accepted in independent package directories |
| OpenWrt scripts | Bash POSIX syntax checks and RPC method listing passed |

## Reproduction and limits

The [initial Linux workflow](https://github.com/heliox-dev/V2RayOrbit/commit/b0096e0bd1c16ae73fb1bc1051fa95aed28979e1) passed all six jobs with 19 scenarios. The Rust suite preserves these and adds a regression test that sets a manual selection with Xray's own CLI and checks that the monitor returns `override_present`.

The [system test](../tests/xray_lab.rs) generates isolated loopback fixtures. Each Xray freedom outbound redirects traffic to a different local TLS responder. The same three reserved DNS names are presented to both paths. The lab checks status handling, failure on the current path, confirmation with a third target, unavailable API, missing or mismatched bindings, manual lock, wrong CA, redirects, failures on both paths, deadlines, request budget, cancellation after a network generation change and invalidation on a configuration edit. It also checks native Observatory data and leaves the Xray file unchanged.

The native observer receives a certificate it does not trust on purpose. The monitor separately trusts only the lab CA. This verifies that native hints are descriptive. A local test cannot reproduce carrier-level filtering, national outages, specific server transports or real endpoint independence.

The two upstream Windows ZIP digests were checked before extraction.

| Xray | SHA-256 |
| --- | --- |
| 26.11.9 | 1262522266337b824f07beb8e1375786b437683b3890105469088f8e17e0a69d |
| 26.12.22 | 911102b2e68f91e38c44a54081657c25c586a1f4119a809b68e24c2e382a369d |

Linux binaries were cross-compiled and checked for expected ELF machine and lack of an interpreter. The initial workflow ran the Linux x86-64 lab, built all three Linux targets and exercised SDK staging. Actual OpenWrt SDK package compilation, device installation and procd and rpcd runtime behavior remain unverified. No physical router, Iranian access line or 24-hour resource benchmark was available. No relative performance or compatibility guarantee follows from these checks.

## Field acceptance checklist

1. Verify correct CPU ABI, install, reboot, upgrade, disable and remove on a lab OpenWrt build.
2. Start with two known paths. Break only one and verify that the other path still returns the exact expected response. Swap paths and repeat.
3. Interrupt WAN during a confirmation round. Confirm there is no proposal using data from the old generation. Exercise the configured WAN with modem reconnects.
4. Compare with Xray leastPing, leastLoad and PassWall2 using the same two servers and matched request budgets. Record at least 30 randomized failures per configuration, false proposals, missed failures and p50/p95 detection times. Recovery requires separate actuation and cannot be inferred from proposals.
5. Record a 24-hour trace of aggregate CPU, peak RSS, free RAM, storage, WAN bytes and comparable throughput. Repeat across at least two lines per operator before making field claims.
6. Share only anonymized summaries. Keep unsupported devices clearly marked.
