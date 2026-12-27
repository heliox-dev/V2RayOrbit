# Phase 5 — LuCI status and operator controls

[Roadmap](../roadmap.md) · [Previous phase](04-openwrt.md) · [Next phase](06-validation.md)

**State** — P5.1 and P5.2 passed the [software and guest checks](../verification.md#phase-5-luci). The [optional page](../luci.md) is available under **Services → V2RayOrbit**. P5.3 remains open pending physical recovery tests.

**Goal** — Let an administrator answer three questions from one page. Which path was checked? Why was a spare proposed or withheld? How old is the decision?

## P5.1 Define the public status contract

Build synthetic JSON fixtures from [Report](../../src/monitor.rs) and [Reason](../../src/policy.rs). Cover all 12 reasons in the [report guide](../../README.md#reading-a-report), `no_snapshot`, null pairs, absent Observatory data, malformed input, unknown fields and an unsupported schema version. Version the display contract before adding required fields.

Validate field types and bound object sizes before rendering. Expose opaque labels, age, sequence, active and spare results, paired votes, duration and remaining budget when known. A displayed proposal expires when its lifetime elapses even if polling stops. Show unavailable for an unknown clock or invalid data. Never present an inferred current selection as measured traffic.

## P5.2 Ship the read-only page first

1. Create a separate optional LuCI package. Keep monitoring and CLI use independent of the UI. Grant the narrowest read permission for the status method. Test that unauthenticated and unauthorized callers cannot read it.
2. Place current condition, last observation age and manual lock first. Show the paired evidence in three host rows with two rounds. Use indices or local aliases. Mark unattempted pairs explicitly. Explain the difference between HTTP timing and packet latency.
3. Poll with at most one outstanding request. Stop when the page is hidden. Back off after errors. Never trigger a new probe on refresh. Avoid persistent browser storage of snapshots.
4. Use plain English, accessible labels, keyboard navigation and text in addition to color. Verify narrow mobile screens, long reason labels and high zoom. Render all remote text as plain text.

## P5.3 Separate operator actions

**Blocked on hardware recovery.** The installed ACL grants only status reads. The [rpcd helper](../../openwrt/v2rayorbit/files/rpc) exposes no action methods. A successful browser or emulated trial cannot establish recovery on a physical router.

After Phase 3 and hardware recovery tests, design a distinct write permission for a small set of typed actions such as freeze and resume. Require authenticated requests, request validation, an expected generation and a fresh status readback. A stale page cannot release a newer manual lock. Keep actions disabled on monitor-only installations. Do not expose shell execution, arbitrary paths, raw gRPC or free-form targets.

## Exit and rollback

For the read-only scope, see the [reproduction steps](../luci.md#reproduce-the-checks) and [removal procedure](../luci.md#installation-and-removal). For control, require a separate authorization test with two sessions. A newer freeze must invalidate the first session's pending resume. Repeat across a service restart and a lost action reply. Reject invalid requests before any mutation and rely on a new authenticated read to resolve uncertainty. The report sequence resets at startup and cannot serve as a lock generation.

Replay each fixture through the UI and compare its explanation with the CLI. Simulate an RPC timeout during an active proposal, a backwards clock jump, a stale tab and a permission change. Verify no expired action remains enabled, no duplicate requests occur and no private data appears in the DOM or logs. Record browser, viewport and firmware. Remove the optional package and its ACL to revert. The monitor must continue reporting through the CLI.
