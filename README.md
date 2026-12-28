# V2RayOrbit

[![CI](https://github.com/heliox-dev/V2RayOrbit/actions/workflows/ci.yml/badge.svg)](https://github.com/heliox-dev/V2RayOrbit/actions/workflows/ci.yml)

**V2RayOrbit** is a Rust monitor for OpenWrt. It checks whether a spare Xray route can reach the same HTTPS destinations as a failing active route. The installed alpha only reports recommendations.

[OpenWrt setup](docs/openwrt.md) · [LuCI status](docs/luci.md) · [Reading a report](#reading-a-report) · [Phase 1–5 review](docs/audit.md) · [Test record](docs/verification.md) · [Roadmap](docs/roadmap.md) · [Agent guide](AGENTS.md) · [Security](SECURITY.md)

The monitor runs alongside one stock Xray-core instance. It leaves DNS, firewall rules and routing unchanged. If both paths fail together, it withholds the recommendation.

The [OpenWrt router plan](docs/passwall.md) includes a separate [encrypted node catalog CLI](docs/passwall.md#pw12-private-node-store). It is a development example and is excluded from the installed monitor.

## Downloads

Select the version under [GitHub Releases](https://github.com/heliox-dev/V2RayOrbit/releases). Windows ZIPs contain the command-line monitor for x64, x86 or ARM64. Extract the ZIP and run `./v2rayorbit.exe check examples/monitor.json` in PowerShell. Xray is installed separately.

On OpenWrt, use the release's **OpenWrt.md** to match the branch and exact package architecture. Check the [installation notes and CPU limits](docs/openwrt.md) and verify your download against **SHA256SUMS.txt**. See [publishing a version](docs/releases.md) for the automated build.

## Recovery experiments

The [trial controller](src/failover.rs) can temporarily select a confirmed spare in the isolated lab. The [test adapter](tests/support/trial.rs) checks the original configuration, WAN generation, child process and native selection before switching. It tests a new HTTPS connection and restores automatic selection only while it can verify ownership. A cancelled trial or failed reset can leave an override in place. The installed monitor has no write adapter. See [trial results and limits](docs/verification.md#phase-2-trial).

The [supervised recovery lab](docs/recovery-lab.md) adds a separate guard process, bounded leases, a manual freeze and a two-round return to the primary. It tests controller and guard crashes against disposable Xray instances. [Phase 3 results](docs/verification.md#phase-3-recovery) include an emulated OpenWrt run under procd. Loss of supervision or uncertain ownership can still leave an override in place. Persistent switching remains disabled.

## Reproduce the local lab

The monitor, SDK staging tool and test harness are written in Rust. Use stable Rust, a C compiler for the TLS dependency, OpenSSL 3 for temporary certificates and an official Xray binary. The lab runs its own Xray process and two HTTPS responders on ephemeral loopback ports. It needs no credentials, real subscription, root access or public test endpoint.

```sh
cargo test --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --check
XRAY_BIN=/path/to/xray cargo test --locked --test xray_lab -- --ignored --skip installed_service --nocapture
```

The first test command skips the external Xray lab. The last command runs it explicitly and leaves out the [package lab](docs/package-lab.md), which needs a disposable OpenWrt guest. Repeat with each pinned version in [CI](.github/workflows/ci.yml). On Windows, set `$env:XRAY_BIN` to the absolute path of `xray.exe` in PowerShell, then run `cargo test --locked --test xray_lab -- --ignored --skip installed_service --nocapture`. Set `OPENSSL` if needed. With dependencies cached, Cargo accepts `--offline`.

## Configuration

Start with [examples/monitor.json](examples/monitor.json). The reserved .test hosts are placeholders. Replace them with **three independent HTTPS hosts** that permit periodic GET requests and return exactly HTTP 204. A certificate error, redirect, 200 page or other status is a failure. DNS names are passed through SOCKS5h. Optional ca_file replaces the default trust roots for a private lab. Both paths use the same CA file contents at startup. Restart after a CA change. Configuration and CA files are limited to 64 KiB and 512 KiB respectively. Target names must have nonempty DNS labels of at most 63 bytes and at most 253 bytes in total, excluding an optional trailing dot.

1. Provide one dedicated loopback SOCKS port per candidate on the same Xray instance. Match each inbound tag to a fixed outbound tag before general rules. The two paths must be different. Verify port-to-tag wiring independently.
2. Set active_inbound to a third, static input representing the active path. It must route to the configured active outbound for all three probes. This release assumes static rules. Avoid inputs subject to random balancing, source-specific rules or user-dependent policies.
3. Set api_port for the loopback RoutingService. Optionally enable ObservatoryService if your core already has an observatory. A configured balancer is an additional manual override guard. V2RayOrbit never infers the current route from a balancer's candidate list.
4. Keep administration local. See [the configuration guide](docs/openwrt.md) for a routing fragment, release limits and SDK instructions.

```sh
cargo run --locked -- check examples/monitor.json
v2rayorbit once config.local.json
v2rayorbit watch config.local.json /tmp/v2rayorbit/status.json
```

`check` validates configuration and client construction. `once` emits one JSON snapshot. `watch` emits one per cycle. A final path selects an atomic snapshot file in a pre-existing private directory. Use a dedicated output file. A successful `once` exit means a report was produced. Read its `reason` to assess the path.

## Reading a report

The optional [LuCI package](docs/luci.md) shows the saved report under **Services → V2RayOrbit**. Version 1 reports include the configured manual lock, cycle duration and remaining HTTP request budget. Refreshing the page sends no probes.

| Reason | Interpretation and next step |
| --- | --- |
| `healthy` | The routine active probe succeeded. This alone cannot establish route identity. |
| `confirmed` | Both rounds qualified. Review the proposed spare and the report age. |
| `inconclusive` | The comparison lacked consistent evidence. Wait for another cycle. |
| `shared_failure` | Both paths failed on every host in the last round. Check the common network, destinations and clock before blaming either server. |
| `route_unknown`, `route_mismatch` | Check API availability, inbound tags and routing rules. |
| `wan_down`, `network_changed` | Check the selected interface and generation file. Wait for a fresh observation. |
| `stale` | The cycle timed out or configuration changed. Restart after editing configuration. |
| `manual_lock`, `override_present` | A local lock or Xray selection takes precedence. Leave the selection intact. |
| `budget_exhausted` | Too few HTTP attempts remain for the next check or pair. Review the profile and request limit. |

## Decision contract

- Routine checks rotate hosts. The active/spare intervals in seconds are eco 90/300, balanced 30/120 and fast 10/60. Spare sampling occurs on the first active tick at or after the interval. Use request_limit to bound HTTP attempts per process over a 24-hour monotonic window. Restarting resets the budget. The default 5,000 is deliberately below a full day of fast sampling.
- A failed active check triggers a read-only TestRoute check of all three inputs against all three destinations. Missing metadata, a route mismatch or a configured balancer override prevents a proposal. Healthy checks do not prove route identity.
- In confirmation, both requests in one pair run concurrently. A vote requires a failed active request and a verified spare response on **that exact host**. Two votes out of three in **each of two fresh rounds**, separated by one second, are required. The initial trigger never votes. The engine rechecks routes before reporting. Observatory hints never vote. The monitor discards hints that arrive after the probe decision and skips the hint request when no probe budget remains.
- WAN and configuration changes invalidate the run. A missing configured WAN file suppresses checks. The optional file format is 'up GENERATION' or 'down'. Keep the WAN file within 256 bytes. Use one nonempty printable ASCII token without whitespace for the generation and an optional final newline. Each new connection needs a new generation. Without a file, connectivity is assumed for scheduling.
- A report contains timing to response headers, status codes by category, counts, zero-based destination indices and optional hints. Each rounds[].pairs entry is ordered active then spare. A null pair was not tried. elapsed_ms includes the proxy and TLS handshake. It does not measure packet loss or raw server ping.
- Only a confirmed report has a proposal. It expires 10 seconds after `timestamp_unix`. Treat old snapshots as unavailable. The monitor loads configuration at startup.

## Scope

This alpha has two configured paths, HTTPS over TCP and a read-only JSON status interface. It does not manage subscriptions, choose DNS providers, monitor UDP quality, switch WANs or migrate sessions. No carrier support claims are made. The OpenWrt integration is experimental. See [verification](docs/verification.md).

Original project code is licensed under [Apache-2.0](LICENSE). Xray is an external dependency licensed separately by its maintainers. This is an independent project.
