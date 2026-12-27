# Phase 4 — OpenWrt packages and hardware

[Roadmap](../roadmap.md) · [Previous phase](03-recovery.md) · [Next phase](05-luci.md)

**State** — P4.1–P4.3 complete in emulated OpenWrt for x86-64, AArch64 and ARMv7 hard-float on 24.10.5 and 25.12.1. [Package, lifecycle and resource results](../verification.md#phase-4-packages). Physical routers remain unverified. The installed monitor remains read-only.

**Goal** — Publish support for specific combinations of device, firmware, ABI and workload. Keep low-memory devices usable and leave unrelated network services intact.

## P4.1 Reproduce the build

1. Inspect [CI](../../.github/workflows/ci.yml), [the staging tool](../../examples/stage.rs), [the recipe](../../openwrt/v2rayorbit/Makefile) and the [SDK instructions](../openwrt.md#sdk-staging). Inventory any additional release tooling on the target branch. Keep one authoritative target list when integrating it.
2. Start with x86-64 and AArch64, followed by ARMv7 hard-float. Consider MIPS only after verifying a compatible toolchain, endianness, ISA and package dependencies. Capture compiler, SDK source, SDK checksum, target triple, libc, CPU baseline, float ABI and exact OpenWrt package architecture.
3. Build from the lockfile. Inspect the ELF machine, class, byte order, program headers and dependencies. Reject mismatches before packaging. Use an emulator or matching target to run `v2rayorbit check`. The staging tool checks only a subset of ABI requirements.
4. Stage into a new SDK package directory. Build with the matching SDK. Inspect the package manifest, executable bits, dependencies, conffiles and disabled UCI default. Verify each supported package format with its own package manager in a disposable image.

## P4.2 Exercise the installed service

Use the [service guide](../openwrt.md#service) and a lab router with an independent management connection. Save a known-good configuration and a recovery image. Begin with the 24.10 and 25.12 firmware families where SDKs and dependencies are available.

| Action | Required observation |
| --- | --- |
| Clean install and reboot | No monitor process until explicitly enabled. Existing Xray settings remain intact. |
| Enable with invalid JSON or absent WAN | Invalid config fails validation. An unavailable WAN suppresses proposals. |
| Start, stop and restart | Exactly one monitor while enabled. Runtime files are private and removed on stop. |
| Reconnect the configured WAN during confirmation | The old generation cannot issue a recommendation. Unrelated interface events have no effect. |
| Call rpcd before and after the first cycle | Return a bounded status or `no_snapshot`. No credentials or private endpoints appear. |
| Upgrade, downgrade and remove | Preserve operator settings according to package policy. Leave no orphan process or stale status. |

Test the [init](../../openwrt/v2rayorbit/files/init), [hotplug](../../openwrt/v2rayorbit/files/iface) and [RPC](../../openwrt/v2rayorbit/files/rpc) hooks under their real supervisors. Record any differences from host shell tests.

## P4.3 Measure resource cost

Run an Xray-only baseline, then each monitoring profile with the same traffic and native Xray probes. Sample once per minute for 24 hours. Save aggregates for peak RSS, free RAM, CPU as a percentage of one core, flash footprint, WAN bytes, request counts, restarts and OOM events. Include a shared outage and a reconnect. Quantify budget exhaustion in fast mode.

Initial design targets for a 256 MiB ARM64 device are at most 20 MiB additional peak memory and under 3 percent of one core on average in steady state. Also record 128 MiB and 512 MiB tiers where available. These are engineering targets, not measured results.

## Exit and rollback

For each supported row, retain the build manifest, lifecycle results and resource summary with commit and Xray version. Label missing hardware as unverified. If a target fails, disable the service, restore the previous package and conffiles, and verify Xray and router management independently. Remove the affected row from support claims until retested.
