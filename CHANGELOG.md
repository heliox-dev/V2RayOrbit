# Changes

## 0.1.0-alpha.2 (unreleased candidate)

- Check the proposed tag, monitor version and OpenWrt package metadata before release builds. The candidate includes the read-only CLI and disabled-by-default OpenWrt service. LuCI remains a separate lab package. No routing control ships.

- Reduce the monitor footprint with full link-time optimization. Remove optional Observatory waits from the decision path and skip them at zero budget.
- Bound configuration, CA, WAN and status inputs. Load the private CA once, validate DNS labels and publish owner-only status files.
- Suspend the trial session on takeover or changed child identity, including simultaneous expiry. Start restoration on lease expiry during a primary round.
- Reject inconsistent LuCI evidence and keep identical report tables in place. See the [combined measurements](docs/audit.md).

- Add an optional read-only LuCI page under Services → V2RayOrbit. Version 1 reports include the manual lock, cycle duration and remaining request budget.

- Fix release IPKs that installed without the rpcd status method because the archive had no directory entries.
- Restart an enabled monitor after a package upgrade. Release packages now carry the same install and removal scripts as SDK packages.
- Reload rpcd after installation and removal, so the status method appears without a reboot.
- Remove the last report when a reload finds the service disabled or its configuration invalid.
- Label SDK packages with the alpha version from Cargo.toml. Earlier SDK builds were labelled 0.1.0, so package managers treat this version as a downgrade. Remove the old package first.
- Reject ARM binaries without EABI5 and stage hard-float and soft-float builds separately.
- Add a package lab that tests installation, service behavior, upgrades, removal and resource use in disposable OpenWrt guests.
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
