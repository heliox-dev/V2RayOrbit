# Phase 6 — Network and performance validation

[Roadmap](../roadmap.md) · [Previous phase](05-luci.md) · [Next phase](07-release.md)

**State** — Planned. No field results are claimed. Design the harness after Phase 1. Use Phase 4 devices for resource measurements and require Phase 3 recovery checks before measuring automatic switching.

**Goal** — Determine where the monitor detects failures more accurately and where controlled switching improves the time to a usable connection at comparable cost.

## P6.1 Build the experiment

Create a Rust benchmark harness outside the installed binary. Reuse [the isolated lab](../../tests/xray_lab.rs) for deterministic failures and independent responder counters. Use a seed to randomize fault order and onset within a polling interval. Record a monotonic timeline with fault onset, first detection, confirmation, write, readback, first validated new connection and recovery of the original path.

Compare a fixed Xray route, Xray leastPing, Xray leastLoad, PassWall2 using Xray and V2RayOrbit. Hold the core version, approved servers, destinations, traffic schedule and fault sequence constant. For each configuration run once at defaults and again with comparable request and byte budgets. Include native observatory traffic. Report any unmatched cost or unavailable baseline.

| Injected condition | Expected observation |
| --- | --- |
| Active route fails, spare works | A timely confirmation followed by a verified new connection in controller mode |
| One target fails across both paths | No recommendation based on that target alone |
| All destinations fail across both paths | Shared failure, bounded retries and zero speculative changes |
| Captive portal, redirect, TLS error or wrong clock | No false success and no relaxation of TLS validation |
| Intermittent loss, jitter and asymmetric delay | Quantified missed detections, false changes and switch frequency |
| WAN reconnect, core restart or configuration edit | No decision from the previous generation |
| Both paths recover or alternate rapidly | Stable selection with hold and switch limits respected |

## P6.2 Define metrics before collecting results

1. Run at least 30 randomized failures per configuration and fault class. Set a common observation deadline in advance. Publish trial counts, misses and timeouts beside latency percentiles. Keep unsuccessful trials visible.
2. Detection time runs from fault onset to confirmation. Recovery time ends at the first successful validated request through the group. Report p50 and p95 in milliseconds. Use a separate denominator for trials eligible for recovery. A monitor-only run has no recovery result.
3. Count inappropriate proposals per healthy or shared-failure trial and inappropriate changes per such trial. Count missed confirmations per eligible isolated failure. Also report switches per hour, bytes per day, peak memory and CPU cost.
4. Calculate relative p95 improvement as `(baseline - candidate) / baseline` only for a positive baseline with comparable completion rates. The proposed speed target is at least 20 percent lower recovery p95 than the best matched-cost baseline with no increase in false changes. Report absolute results and uncertainty even when the target is missed.

## P6.3 Run opt-in field pilots

Use participating operators' own connections and destinations with permission. Keep the public dataset aggregated. Initial coverage candidates in Iran include MCI, Irancell and Rightel for mobile, TCI, Shatel and Asiatech for fixed access, plus fiber and TD-LTE connections. These names define a test backlog. They carry no compatibility guarantee.

For each proposed claim, use at least two independent lines per provider and access type, with peak and off-peak windows. Record firmware, ABI, software versions, access class, profile, protocol, address family, duration and aggregate outcomes. Test modem reconnects with and without a router interface event. Use separate rows for IPv4, IPv6 and future UDP tests. Never infer UDP health from HTTPS.

Omit subscriber IDs, public addresses, cell identifiers, precise locations, browsing history and raw logs. Local labels may distinguish lines during a run. Remove them before sharing. A simultaneous outage only establishes that tested paths were unavailable.

## Exit and rollback

Publish a reproducible manifest, aggregate rows, exclusions and counterexamples in the [verification record](../verification.md) or a linked report. Label synthetic and field results separately. Repeat unexpected findings with the same seed. Stop a pilot on user disruption, budget overrun or uncertain route ownership. Restore the original selection and confirm normal connectivity before continuing.
