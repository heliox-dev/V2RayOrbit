# Phase 1 — Read-only monitor

[Roadmap](../roadmap.md) · [Verification](../verification.md) · [Next phase](02-trials.md)

**State** — Implemented on the development branch. Preserve these behaviors when extending the system. Physical installation belongs to Phase 4.

**Goal** — Produce a short-lived recommendation from independent HTTPS observations without changing Xray, the firewall, DNS or the user's configuration.

## P1.1 Validate inputs and prove routing

Start in [config.rs](../../src/config.rs), [xray.rs](../../src/xray.rs) and [monitor.json](../../examples/monitor.json). Reject unknown keys, duplicate ports, invalid tags, credentials, query strings, fragments and duplicate normalized hostnames. A missing API or active binding permits observation but blocks confirmation.

Use two dedicated loopback SOCKS inbounds, each pinned to one outbound. Check the representative current inbound and both test inbounds with `TestRoute` for all three hosts. Independently prove the actual port mapping with the [local responders](../../tests/support/mod.rs). Keep the operator's native override authoritative. Test a real manual selection on both pinned Xray versions. The target is protobuf field 2 in `OverrideInfo`.

## P1.2 Bound probes and compare pairs

Trace [probe.rs](../../src/probe.rs), [monitor.rs](../../src/monitor.rs) and [policy.rs](../../src/policy.rs). Use one exact HTTP 204 over verified HTTPS as success. Rotate the routine target. A failed active probe starts investigation and never counts as a vote. Reserve two attempts before launching a concurrent pair. End a round early after two decisive pairs.

| Active and spare on the same host | Vote |
| --- | --- |
| Known failure and verified response | One |
| Both succeed, both fail or only the spare fails | Zero |
| Either is unknown or absent | Zero |

Require two qualifying rounds separated by one second, then recheck routing. Invalidate the result on a WAN generation or configuration change. Back off after shared failures and WAN loss. A configuration edit during a cycle must produce a stale report without a proposal. Treat the budget as process-local. A restart resets it.

## P1.3 Publish a minimal report

Check [main.rs](../../src/main.rs) and the [reason table](../../README.md#reading-a-report). Preserve the distinction between successful report generation and healthy connectivity. Emit a proposal and ten-second lifetime only for `confirmed`. Write status via a temporary file in the same private directory. Preserve configuration, CA and WAN files. Keep hostnames, file paths and certificate material out of reports.

## Acceptance and regression procedure

1. Run the [standard suite](../../AGENTS.md#verification). Preserve the enumeration of 729 single-round combinations, the independent two-round tests and every veto.
2. Run the [Xray lab](../../tests/xray_lab.rs) on both versions. Verify healthy paths, asymmetry, shared failure, redirect, TLS rejection, deadlines, budget exhaustion, manual override and WAN cancellation. The first 20 scenarios cover the monitor.
3. Compare the core configuration before and after the test. Verify the process survives and each probe reaches the intended responder. Retain the failed case as a regression fixture if behavior changes.

**Rollback** — Stop the monitor and disable its service. Restore the last tested binary and configuration together. No Xray cleanup should be needed from the monitor.
