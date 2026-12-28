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

## PW1.2 Private node store

The [store](../examples/nodes/store.rs) is a separate CLI example. Build with `cargo build --locked --release --example nodes`. Use a private local directory outside the checkout, under a trusted parent. On OpenWrt use mode 0700 and the account that owns the directory. On Windows restrict the directory ACL to your account before use. Windows inherits those ACLs and the tool does not verify them.

Pipe a strong, unique passphrase on the first line of stdin (16–256 bytes followed by a newline). For init, add and edit, append JSON to that stream. Use a password manager or a private file kept separately from the vault. Never use a command argument or an interactive terminal for the passphrase. Losing it makes the catalog unrecoverable. Use opaque IDs because list and command arguments expose them.

The following POSIX example assumes `nodes` is on PATH, `KEY` points to a protected single-line passphrase file ending in a newline and `XRAY_BIN` is the absolute path to a trusted core. Use a new directory for the example.

```sh
set -eu
umask 077
db="$HOME/orbit-private"
mkdir -m 700 "$db"
cat "$KEY" examples/nodes.json | nodes store "$db" init
nodes store "$db" list < "$KEY"
nodes store "$db" select backup < "$KEY"
nodes store "$db" test "$XRAY_BIN" < "$KEY"
nodes store "$db" delete backup primary < "$KEY"
nodes store "$db" rollback < "$KEY"
```

| Command after `nodes store DIR` | Behavior |
| --- | --- |
| `init` | Import the existing version 1 catalog once. Refuse an existing vault. |
| `add` | Append one JSON node object with a unique ID. |
| `edit ID` | Replace one entire node object. A renamed selection follows the new ID. |
| `select ID` | Save the selection without changing traffic. |
| `delete ID [REPLACEMENT]` | Require a different existing replacement when removing the selected node. The catalog cannot be empty. |
| `list` | Print IDs, protocol names and a star beside the selection. |
| `test ABSOLUTE_XRAY_PATH` | Check only the selected node using Xray test mode. |
| `rollback` | Restore the single previous generation and consume the undo record. |
| `purge` | Discard the undo record. This cannot erase previous backups or flash blocks. |

For add or edit, use a single object like the following. Replace the sample with a private stream for actual use.

```sh
{ cat "$KEY"; printf '%s\n' '{"id":"third","host":"c.example.test","port":443,"auth":{"trojan":"synthetic-only"}}'; } | nodes store "$db" add
cat "$KEY" node.local.json | nodes store "$db" edit third
```

The V2N1 file contains a random 16-byte salt, a random 12-byte nonce and AES-256-GCM ciphertext with the entire header authenticated. The key is derived using PBKDF2-HMAC-SHA256 with 600,000 iterations. Each save uses fresh randomness. Both the current and previous catalogs are encrypted together. A deleted credential can still be recovered by rollback until purge or the next edit. Protect plaintext imports separately. The vault does not prevent replacement by an older valid copy.

Writers lock `nodes.lock` before reading, validate the resulting catalog, sync an encrypted temporary file and rename it in the same directory. Unix also syncs the directory. A busy lock fails without overwriting data. A directory sync error means the rename already happened. Inspect the selection before retrying. Do not remove the lock file during use.

## PW1.3 Compatibility and handoff

[Verification](verification.md#pw12-and-pw13-node-management) covers the selected VLESS and Trojan profiles on two x86-64 OpenWrt guests. Xray 25.1.30 uses nested outbound settings. The newer tested versions use flat settings. Validation checks syntax only. No listener or router service is installed. To retire the example, stop invoking it and keep or securely dispose of its private directory according to your backup policy.

PW1 is complete for this CLI scope. PW2 starts with an isolated Xray process and a loopback request through the selected node. No persistent routing changes are authorized by selection.
