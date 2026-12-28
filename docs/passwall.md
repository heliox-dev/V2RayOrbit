# OpenWrt router plan

[Monitor roadmap](roadmap.md) · [Verification](verification.md) · [Security](../SECURITY.md)

Goal: let an OpenWrt administrator select a proxy, assign traffic to it and recover from failure through LuCI. Passwall is the functional reference. Xray-core is the only engine. Work starts from monitor commit `3e225f4` on a separate development branch. Existing monitor releases remain read-only.

| Phase | Deliverable | Acceptance test |
| --- | --- | --- |
| PW1 | Local node catalog, selection, validation and private persistence | Invalid edits preserve the previous catalog. Every supported node passes the pinned Xray checks. |
| PW2 | Manage a dedicated Xray process with procd and an explicit loopback SOCKS endpoint | A controlled request exits through the selected node. Failed startup restores the previous instance. No change to other Xray instances. |
| PW3 | LuCI node editor, start/stop, selection and status | An authorized operator can change a node and revert. Read-only users never receive secrets or write access. |
| PW4 | Device and destination rules, proxy-only and direct policies, DNS and firewall integration | Verify actual egress, DNS handling, IPv4 and IPv6, router access and removal on disposable OpenWrt guests. A failed proxy-only route must never fall back to direct. |
| PW5 | Link import and subscription refresh with explicit review | Parse synthetic links offline first. Reject malformed or oversized updates. Preserve local edits and stable selections. |
| PW6 | Opt-in health-based failover and recovery | Reuse paired observations and the manual lock. Require crash, restart, ownership and hardware recovery tests before enabling persistent switching. |
| PW7 | Distribution and migration | Test upgrade, rollback and uninstall on claimed routers. Verify package provenance, resource limits and documented coexistence with other managers. |

Each phase depends on the preceding acceptance test. Keep changes disabled on installation. Never overwrite another application's generated configuration. Only test network changes on disposable guests or explicitly designated lab devices.

## PW1.1 Offline catalog

Implemented in the [Rust example](../examples/nodes.rs). The administrator supplies a version 1 JSON document on standard input. The tool validates the whole catalog before it can invoke Xray. It reports the selected entry by one-based position. Selection has no runtime effect yet.

- Input is limited to 64 KiB and 1–64 nodes. IDs are unique, case-sensitive and use 1–32 ASCII letters, digits, underscores or hyphens. The selected ID must exist.
- Supply a DNS hostname and port 1–65535. Use one canonical UUID for VLESS or a 1–256 character printable non-space ASCII Trojan password. Only TCP with TLS and the same hostname for SNI is covered. No IP literals, URI import, REALITY, WebSocket, VMess or UDP in this step.
- For each node the tool builds one isolated configuration with one loopback SOCKS inbound and a single outbound. It pipes the configuration to a trusted Xray executable in test mode and discards child output. There is no config export, listener, connection test or route change.

Run from the repository root with the [synthetic example](../examples/nodes.json). Use only a trusted absolute path to the core. Keep real catalogs outside the repository in a private directory. Never put secrets in command arguments.

```sh
cargo run --locked --example nodes -- check < examples/nodes.json
cargo run --locked --example nodes -- test "$XRAY_BIN" < examples/nodes.json
```

In PowerShell use the following with an absolute path in `XRAY_BIN`.

```powershell
Get-Content -Raw examples/nodes.json | cargo run --locked --example nodes -- test $env:XRAY_BIN
```

## Next steps

- **PW1.2** Add create, update, delete and select operations with a private versioned store. Validate before atomic replacement. Reject deletion of the selected node without a replacement. Test concurrent saves, interrupted writes, permissions, imports from earlier versions and rollback.
- **PW1.3** Validate the selected profile on the Xray versions shipped by the intended OpenWrt feeds. Test rejected profiles and credential redaction. Measure memory and storage cost on a guest. Add VMess or additional transports only with separate fixtures and compatibility checks.

To roll back PW1.1 stop using the development example. It writes no catalog, installs no service and changes no router settings.
