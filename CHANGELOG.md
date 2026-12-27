# Changes

## Unreleased

- Add an optional read-only LuCI page under Services → V2RayOrbit. Version 1 reports include the manual lock, cycle duration and remaining request budget.

- Add a separate lab recovery guard with bounded leases, ownership checks, a manual freeze and verified return to the primary. Exercise worker loss under procd on a disposable OpenWrt image.

- Bind each disposable Xray trial to a fresh confirmation, the original inputs and one child process. Suspend trials after cancellation or uncertain readback. The installed monitor stays read-only.
- Consolidate the English guides and add phase plans and instructions for coding agents.
- Move the HTTPS lab and SDK staging tool to Rust. Run the full suite with Cargo.
- Correct the protobuf field for a native Xray balancer override. A manual selection now suppresses an otherwise valid proposal.

## 0.1.0-alpha.1

- Monitor two pinned Xray paths over SOCKS5 with remote DNS and HTTPS 204 validation.
- Require fresh, paired confirmation on two independent rounds.
- Read Xray routing metadata and optional observatory hints.
- Add OpenWrt staging, procd, hotplug and read-only status integration.
- Add deterministic tests and an offline two-responder lab.

Automatic routing changes and production hardware certification remain outside this alpha.
