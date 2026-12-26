# V2RayOrbit

[![CI](https://github.com/heliox-dev/V2RayOrbit/actions/workflows/ci.yml/badge.svg)](https://github.com/heliox-dev/V2RayOrbit/actions/workflows/ci.yml)

**Compare two Xray routes on OpenWrt before switching.** V2RayOrbit is a read-only monitor written in Rust. This is the first alpha release.

[راهنمای فارسی](docs/fa.md) · [Test record](docs/verification.md) · [OpenWrt](docs/openwrt.md) · [Security](SECURITY.md)

## Downloads

Select the version under [GitHub Releases](https://github.com/heliox-dev/V2RayOrbit/releases). Windows ZIPs contain the command-line monitor for x64, x86 or ARM64. Extract the ZIP and run `./v2rayorbit.exe check examples/monitor.json` in PowerShell. Xray is installed separately.

On OpenWrt, use the release's **OpenWrt.md** to match the branch and exact package architecture. Check the [installation notes and CPU limits](docs/openwrt.md) and verify your download against **SHA256SUMS.txt**. See [publishing a version](docs/releases.md) for the automated build.

When a request fails on the current path, can a spare reach the **same destinations** under the same deadline? V2RayOrbit checks twice and records a short-lived recommendation. If both routes fail together, it withholds the recommendation. It never writes to the Xray API or edits DNS, firewall or routes.

V2RayOrbit is an independent project. It uses Xray-core as its only supported proxy engine.

## Reproduce the local lab

The monitor, SDK staging tool and test harness are written in Rust. Use stable Rust, a C compiler for the TLS dependency, OpenSSL 3 for temporary certificates and an official Xray binary. The lab runs its own Xray process and two HTTPS responders on ephemeral loopback ports. It needs no credentials, real subscription, root access or public test endpoint.

```sh
cargo build --locked
cargo test --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --check
XRAY_BIN=/path/to/xray cargo test --locked --test xray_lab -- --ignored --nocapture
```

On Windows use the paths to the .exe files and set the OPENSSL environment variable if necessary. After dependencies have been fetched, Cargo accepts --offline. The local lab itself uses only loopback.

## Configuration

Start with [examples/monitor.json](examples/monitor.json). The reserved .test hosts are placeholders. Replace them with **three independent HTTPS hosts** that permit periodic GET requests and return exactly HTTP 204. A certificate error, redirect, 200 page or other status is a failure. DNS names are passed through SOCKS5h. Optional ca_file replaces the default trust roots for a private lab.

1. Provide one dedicated loopback SOCKS port per candidate on the same Xray instance. Match each inbound tag to a fixed outbound tag before general rules. The two paths must be different. Verify port-to-tag wiring independently.
2. Set active_inbound to a third, static input representing the active path. It must route to the configured active outbound for all three probes. This release assumes static rules. Avoid inputs subject to random balancing, source-specific rules or user-dependent policies.
3. Set api_port for the loopback RoutingService. Optionally enable ObservatoryService if your core already has an observatory. A configured balancer is an additional manual override guard. V2RayOrbit never infers the current route from a balancer's candidate list.
4. Keep administration local. See [the configuration guide](docs/openwrt.md) for a routing fragment, release limits and SDK instructions.

```sh
cargo run --locked -- check examples/monitor.json
v2rayorbit once config.local.json
v2rayorbit watch config.local.json /tmp/v2rayorbit/status.json
```

check validates configuration and client construction only. once emits one JSON snapshot, watch emits one per cycle. A final path selects an atomic snapshot file in a pre-existing, private directory. Use a dedicated output file. Process exit success means a report was produced, not that the path is healthy.

## Decision contract

- Routine checks rotate hosts. The active/spare intervals in seconds are eco 90/300, balanced 30/120 and fast 10/60. Spare sampling occurs on the first active tick at or after the interval. Use request_limit to bound HTTP attempts per process over a 24-hour monotonic window. Restarting resets the budget. The default 5,000 is deliberately below a full day of fast sampling.
- A failed active check triggers a read-only TestRoute check of all three inputs against all three destinations. Missing metadata, a route mismatch or a configured balancer override prevents a proposal. Healthy checks do not prove route identity.
- In confirmation, both requests in one pair run concurrently. A vote requires a failed active request and a verified spare response on **that exact host**. Two votes out of three in **each of two fresh rounds**, separated by one second, are required. The initial trigger never votes. The engine rechecks routes before reporting. No status from Observatory can cast a vote.
- WAN and configuration changes invalidate the run. A missing configured WAN file suppresses checks. The optional file format is 'up GENERATION' or 'down'. Each new connection needs a new generation. Without a file, connectivity is assumed for scheduling.
- A report contains timing to response headers, status codes by category, counts, zero-based destination indices and optional hints. Each rounds[].pairs entry is ordered active then spare. A null pair was not tried. elapsed_ms includes the proxy and TLS handshake. It does not measure packet loss or raw server ping.
- Only a confirmed report has a proposal, valid for 10 seconds after timestamp_unix. All other reasons suppress changes. Health errors are separate from wan_down, budget_exhausted, stale, network_changed, route_unknown, route_mismatch, override_present and manual_lock. Treat stale snapshots as unavailable. Files are loaded once. Restart after a configuration change.

## Scope

This alpha has two configured paths, HTTPS over TCP and a read-only JSON status interface. It does not manage subscriptions, choose DNS providers, monitor UDP quality, switch WANs or migrate sessions. No carrier support claims are made. The OpenWrt integration is experimental. See [verification](docs/verification.md).

Original project code is licensed under [Apache-2.0](LICENSE). Xray is an external dependency, licensed separately by its maintainers. This is an independent project.
