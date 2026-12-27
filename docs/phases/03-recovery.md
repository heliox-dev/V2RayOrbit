# Phase 3 — Supervised recovery

[Roadmap](../roadmap.md) · [Previous phase](02-trials.md) · [Next phase](04-openwrt.md)

**State** — Planned. Requires Phase 2 fault tests. The components below are proposals. Keep the default build read-only and use a disposable router image for fault injection.

**Goal** — Recover from a failed path even when the controller exits between applying and verifying a change. Support one explicitly managed balancer, two approved outbounds and a known automatic baseline.

## P3.1 Model ownership and transitions

Create a Rust recovery module beside [failover.rs](../../src/failover.rs). Implement pure transitions with a monotonic test clock before connecting to Xray.

| State | Required evidence | Next action |
| --- | --- | --- |
| Observing | Fresh confirmation and explicit opt-in | Validate the allowlist, lock, group, instance identity and current route. |
| Prepared | Exclusive local ownership and acknowledged guard | Save the baseline and issue one bounded override. |
| Verifying | Exact override readback | Open a fresh HTTPS connection through the group. |
| Active | Expected path and 204 confirmed | Renew a bounded lease only while health and ownership remain valid. |
| Restoring | Failure, operator stop or expired lease | Compare identity and live target before restoring the known baseline. |
| Suspended | Unknown state, unexpected writer or failed reset | Stop new writes, surface the reason and require reconciliation. |

For a proxy-only group, reject direct, management, unknown and unapproved outbounds including implicit fallback. A selection with the same tag cannot prove who issued it. Require a dedicated group. Disable control if other writers cannot be excluded.

## P3.2 Build a separate recovery guard

1. Define a versioned, size-limited record in a private runtime directory. Include a lease ID, boot and core instance identity, configuration generation, group, previous selection, intended target and monotonic expiry. Store no endpoints or credentials.
2. Use atomic replacement and a single local owner. Start the guard separately under procd. The controller must receive the guard's acknowledgement before the first write. A pending record must cover a crash between the write and its response.
3. On timeout, read the live instance and selection. Clear only a matching, owned temporary override in the same generation. Record uncertainty, stop and notify the operator for mismatches. Never infer ownership from a surviving file alone.
4. On restart, reconcile first. Reject stale records from a different boot or core. Bound retries and back off during API loss. Expose unresolved recovery even if the primary monitor has stopped.

## P3.3 Verify recovery and limit oscillation

After every change, measure the first verified response on a new connection. Keep an unhealthy spare from becoming a permanent override. Require independent fresh rounds before returning to a recovered primary. Use a configurable hold period and a per-window switch limit. Provide a manual freeze and a documented stop procedure. Existing TCP sessions cannot migrate.

## Exit and rollback

Use a test supervisor to terminate the controller at every transition. Repeat for guard loss, both processes exiting, partial record writes, a restarted core, API timeouts, clock changes, WAN replacement, manual takeover and two competing controllers. Record the observed override and actual next request. Require zero unauthorized writes and zero direct fallbacks. For simultaneous failures, document any interval without supervision. Block general enablement while unbounded overrides remain possible.

To roll back, suspend decisions, reconcile any owned override, confirm the prior route and disable the writer and guard. Preserve a redacted diagnostic if reconciliation is uncertain. Return to the read-only monitor.
