# Package lab

[Phase 4 plan](phases/04-openwrt.md) · [Measured outcomes](verification.md#phase-4-packages) · [Roadmap](roadmap.md)

This lab installs a real package in a disposable OpenWrt guest and tests it with the guest's own opkg or apk, procd, netifd and rpcd. It changes packages, services and the WAN interface. Never run it on a router you use.

The [guest test](../tests/support/service.rs) starts its own Xray and two local TLS responders. Monitor probes stay on the guest's loopback interface. Only the installation of `xray-core` needs the internet.

## Prepare the files

1. Build the static monitor and the test harness for the guest's architecture.

   ```sh
   cargo build --locked --release --target aarch64-unknown-linux-musl --bin v2rayorbit
   cargo test --locked --release --target aarch64-unknown-linux-musl --test xray_lab --no-run
   ```

2. Build two package revisions with the [SDK](openwrt.md#sdk-staging) or the [release packager](../release/package.py). They need different version strings so that upgrades and downgrades are real. For the second SDK revision, change `PKG_RELEASE` in the staged Makefile.
3. Generate throwaway certificates as shown in the [recovery lab](recovery-lab.md#run-with-procd-in-a-disposable-guest).
4. Download the matching `armsr` or `x86-64` ext4 image from the official OpenWrt release and check it against the published `sha256sums`.

## Boot a guest

Give the guest two network cards, LAN first and WAN second. Use a disk overlay or a copy of the image, because the lifecycle test reboots and must keep its changes. QEMU's user network is enough. Turn off IPv6 on the WAN card if the host has no IPv6 route, or package downloads can fail at random.

| Guest | Boot method used in the recorded runs |
| --- | --- |
| x86-64 | Combined image with BIOS |
| ARMv8, 256 MiB or more | Combined EFI image with the EDK2 firmware from QEMU |
| ARMv8, 128 MiB | OpenWrt `generic-kernel.bin` through `-kernel`, because UEFI leaves too little memory |
| ARMv7 | OpenWrt `generic-kernel.bin` through `-kernel`, with `root=/dev/vda2 rootwait` |

Install `xray-core` from the guest's feed. Copy the harness to `/root/orbit/lab`, the packages to `old.ipk` and `new.ipk` or `old.apk` and `new.apk`, and the certificates to `/root/orbit/certs`.

## Run the lifecycle

Run the stages in this order. Reboot after `install` and after `service`.

```sh
cd /root/orbit
export ORBIT_TEST_DISPOSABLE=1 ORBIT_TEST_PACKAGES=$PWD ORBIT_TEST_CERTS=$PWD/certs
ORBIT_TEST_STAGE=install ./lab --ignored --exact installed_service --nocapture
```

| Stage | What it checks |
| --- | --- |
| `install` | Clean install, file modes, disabled default, status method without a reboot |
| `boot` | No monitor after a reboot until it is enabled |
| `service` | Invalid configuration, absent WAN, repeated start, restart, recommendation, WAN reconnect during confirmation, crash, configuration edit, UCI switch and stop |
| `autostart` | An enabled monitor starts after a reboot |
| `replace` | Upgrade and downgrade while enabled, upgrade while disabled, edited settings kept |
| `remove` | No process, hook or runtime file remains. Other settings are unchanged. |

A passing stage prints `STAGE-PASS`. Discard the guest after a failure, because later stages depend on earlier ones.

## Measure resource use

Install one package in a fresh guest, then run the `measure` stage. `ORBIT_TEST_PROFILE` is `none`, `eco`, `balanced` or `fast`. `none` is the Xray-only baseline with the package installed and disabled.

```sh
ORBIT_TEST_STAGE=measure ORBIT_TEST_PROFILE=balanced ORBIT_TEST_MINUTES=1440 \
  ./lab --ignored --exact installed_service --nocapture
```

The test sends one user request per minute through Xray. Both paths return 503 for one hour starting at one third of the run, and the WAN reconnects at two thirds. It prints one `SAMPLE` line per minute with these fields: minute, monitor RSS in KiB, monitor CPU ticks, Xray CPU ticks, available memory in KiB, loopback bytes and monitor requests. A `SUMMARY` line in JSON follows.

A guest day can run faster than real time on an instruction-counted clock. The recorded runs used these QEMU options with one virtual CPU.

```sh
-accel tcg,thread=single -smp 1 -icount shift=1,sleep=off
```

Each guest instruction then takes 2 ns of guest time and idle time is skipped. CPU percentages refer to that virtual core of 500 million instructions per second. They leave out cache misses and real memory latency, so they cannot replace a measurement on a router.

## Compare cycle latency

In a disposable x86-64 guest with the same Xray, certificates and environment variables, put the two trusted executable monitor builds at `$ORBIT_TEST_PACKAGES/before` and `$ORBIT_TEST_PACKAGES/after`. Run the following alongside the lab files.

```sh
ORBIT_TEST_STAGE=latency ./lab --ignored --exact installed_service --nocapture
```

The test alternates execution order for ten samples per binary per scenario. The first array is the baseline. The second is the candidate. The metric is `duration_ms` in the monitor report. It excludes program startup, publication and time until the next polling tick. The silent scenario points the optional Observatory client at a loopback listener that accepts no RPCs while the HTTPS probes remain healthy. Confirmation uses a real routing API and preserves the one-second minimum gap.

## Upgrade from a previous lab revision

Use a fresh disposable overlay for each package format and CPU. Verify the SHA-256 of both packages against their respective manifests. In the lab package directory, use the local alpha.1 fixture as `old.ipk` or `old.apk` and the downloaded alpha.2 candidate as `new.ipk` or `new.apk`. The old fixture predates the oversized status check. Run the full install and reboot stages on the candidate separately.

Install the old fixture with the guest package manager, validate its configuration and wait for `ubus call v2rayorbit status` to return `no_snapshot`. In the isolated lab only, use the example configuration with `request_limit` set to 4321. Record the enabled state with UCI and notify procd before the replacement stage. Editing the configuration file alone leaves the previous reload state stale.

```sh
set -e
uci set v2rayorbit.main.enabled=1
uci commit v2rayorbit
reload_config
/etc/init.d/v2rayorbit restart
ORBIT_TEST_STAGE=replace ./lab --ignored --exact installed_service --nocapture
v2rayorbit --version
v2rayorbit check /etc/v2rayorbit.json
ORBIT_TEST_STAGE=remove ./lab --ignored --exact installed_service --nocapture
```

Confirm both version transitions in the output, followed by the upgrade while disabled. Check that the installed CLI reports the candidate version before removal. Discard the overlay even when a test fails.

## Stop and clean up

Power off the guest and delete its disk overlay, certificates and packages. Nothing on the host needs to be restored.
