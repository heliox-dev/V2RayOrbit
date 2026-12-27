# Phase 2 — Reversible Xray trials

[Roadmap](../roadmap.md) · [Previous phase](01-monitor.md) · [Next phase](03-recovery.md)

**State** — Active. The [trial policy](../../src/failover.rs) and [test adapter](../../tests/support/trial.rs) run only in the isolated lab. Start with P2.2. Do not add a production switch command in this phase.

**Goal** — Prove that a fresh proposal can change a new connection through one dedicated balancer and restore the original state without replacing a user's selection.

## P2.1 Preserve the working experiment

[The fixture](../../tests/xray_lab.rs) owns a child Xray instance with two pinned probes and a balanced current input. The balancer falls back deterministically to node A. The active responder returns 503. The spare returns 204 during confirmation.

Keep three end-to-end cases. A healthy spare must receive one new group request. A spare that starts redirecting after confirmation must fail verification. A user override placed after confirmation must block the write. In both switch cases, read back the cleared selection and prove a new connection reaches A again. A restored route can still be unhealthy.

## P2.2 Bind the trial to its original inputs

**First regression** — The current lab adapter reads the configuration after confirmation. A change between the decision and that read could become the accepted baseline. Build a deterministic hook between decision completion and trial entry. Change only `manual_lock` at that point. Assert zero writes and zero new spare requests.

1. Split fixture setup from confirmation. Write the test configuration once and capture its exact bytes, WAN generation, allowed pair, balancer identity and monotonic start before invoking the monitor. Avoid rereading a status file as authority.
2. Construct a single-use decision only for a matching confirmed spare. Reject empty, mismatched, expired or future inputs. Keep the ten-second upper bound. Inject a clock for boundary tests.
3. Recheck the original inputs and the native selection immediately before writing. Treat unavailable state as a veto. If an input changes after a write, stop verification and reconcile ownership before any cleanup.
4. Repeat with an edited tag, missing configuration, WAN reconnect, missing WAN file and expiry exactly at the deadline. Assert the original selection, write count and responder counts. Keep file contents out of diagnostics.

## P2.3 Exercise ambiguous outcomes

Extend the fake control in `src/failover.rs` and the real lab independently. Use a typed request for each RPC and compare readback with Xray's own CLI. Keep RPC and HTTP deadlines explicit.

| Injected event | Expected behavior |
| --- | --- |
| Missing initial readback or pre-existing override | Zero writes |
| Write applied but acknowledgement lost | Read before any reset. Never repeat the switch blindly. |
| Verification times out or returns 302 | Mark the trial failed and restore only a still-owned target. |
| Another target appears during verification | Return `SelectionChanged` and leave it alone. |
| Reset fails or readback disappears | Return `StateUnknown` and prohibit another trial until reconciled. |
| WAN change or Xray restart | Discard the decision. Never apply it to a new instance. |

Add deterministic cancellation points before and after each await that can change state. Document any point at which losing the process leaves a selection behind. Phase 3 owns process-independent recovery.

## Exit and rollback

Run the [standard checks and both labs](../../AGENTS.md#verification). Require the mutation tests above, an unchanged core file and no write RPC connected to the installed monitor. Record exact outcomes for each failure case. The API has no atomic compare-and-set. Restrict experiments to an exclusive child process. Destroy that process on teardown, including assertion failure. Stop this phase if the lab cannot prove exclusive ownership.
