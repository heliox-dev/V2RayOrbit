# Phase 8 — Optional extensions

[Roadmap](../roadmap.md) · [Previous phase](07-release.md)

**State** — Deferred proposals. These tasks are independent options after the stable baseline. Select one based on measured user needs. No feature in this plan is a requirement for the initial monitor release.

## P8.1 More than two candidates

Start with [the policy](../../src/policy.rs) and [monitor](../../src/monitor.rs). Introduce an explicit upper bound on authorized spares and a deterministic scheduler with a global attempt budget. Pair each spare with an active observation on the same host and generation. Never combine votes from different spares. Break ties deterministically. Keep the two-path configuration backward compatible.

Replay permutations of three and four candidates, stale samples, a starving last candidate, simultaneous failures and budget exhaustion mid-round. Compare memory, WAN cost and detection time with the original pair. Disable the extension if fairness or isolation cannot be demonstrated.

## P8.2 Latency recommendations

Keep the first version observational. Compare successful paired requests on matched destinations. An initial hypothesis requires at least 20 percent and 40 ms improvement over three complete comparisons, with at least a minute between speed-driven changes. Treat the values as experiment settings. Keep failure handling independent.

Test large jitter, alternating winners, tied medians, slow TLS, missing pairs and asymmetric host load. Publish change frequency, false recommendations and added traffic using [Phase 6](06-validation.md). Do not promote the policy when cost or instability outweighs the measured benefit.

## P8.3 Address families and transports

Add separate observation identities for protocol, address family and access path. Introduce IPv6 fixtures with independently controlled reachability. Design a dedicated UDP responder with bounded payloads and timeouts before exposing UDP results. Keep HTTPS evidence scoped to its own transport.

Test IPv4-only, IPv6-only, dual-stack and partial failures. Verify that success on one family cannot overwrite a failure on the other. Keep unavailable capabilities visible and off by default.

## P8.4 Multiple WANs and profiles

Partition observations, budgets, locks and generation IDs by configured interface. Verify actual egress using independent lab responders. A modem change can occur without a router interface event. Provide a manual way to invalidate old observations. Keep network selection local and avoid collecting provider or subscriber identifiers.

Simulate two interfaces reconnecting in opposite order, an interface rename and a modem reconnect with no hotplug event. Reject stale decisions and prevent one interface from spending the entire device budget. Restore the original single-WAN behavior when the feature is disabled.

## P8.5 Configuration and UI expansion

Evaluate subscription import, DNS management and richer dashboards as separate proposals. Each needs a documented user problem, data-flow diagram, ownership model, failure tests and a reversible migration. Start with offline validation of synthetic inputs. Avoid automatic changes to another application's generated configuration. Keep secrets out of status, exports and support reports. Application identification and browsing history are outside this roadmap.

## Exit and rollback

For each accepted option, write a focused change record containing the default-off behavior, compatible configuration version, resource delta, evidence and removal procedure. Re-run the [baseline lab](../../AGENTS.md#verification) with the option disabled. Require equivalent decisions and unchanged old configurations. Roll back one extension at a time and rerun its baseline comparison.
