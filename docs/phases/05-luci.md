# Phase 5 — LuCI status and operator controls

[Roadmap](../roadmap.md) · [Previous phase](04-openwrt.md) · [Next phase](06-validation.md)

**State** — Planned. The existing [rpcd helper](../../openwrt/v2rayorbit/files/rpc) exposes a status method. A LuCI package and web access policy have yet to be implemented.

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

After Phase 3 and hardware recovery tests, design a distinct write permission for a small set of typed actions such as freeze and resume. Require authenticated requests, request validation, an expected generation and a fresh status readback. A stale page cannot release a newer manual lock. Keep actions disabled on monitor-only installations. Do not expose shell execution, arbitrary paths, raw gRPC or free-form targets.

## Exit and rollback

Replay each fixture through the UI and compare its explanation with the CLI. Simulate an RPC timeout during an active proposal, a backwards clock jump, a stale tab and a permission change. Verify no expired action remains enabled, no duplicate requests occur and no private data appears in the DOM or logs. Record browser, viewport and firmware. Remove the optional package and its ACL to revert. The monitor must continue reporting through the CLI.
