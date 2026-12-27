# OpenWrt integration

Use a lab device and an SDK matching its OpenWrt branch and CPU ABI. The Rust staging tool prepares a package directory for the SDK. It does not install software on the router. The [package lab](package-lab.md) has tested packages in emulated guests. No physical router has been tested.

## Release packages

Read `/etc/openwrt_release` on your router. Find `DISTRIB_RELEASE` and `DISTRIB_ARCH`, then use the corresponding row of **OpenWrt.md** in [Releases](https://github.com/heliox-dev/V2RayOrbit/releases). Use the branch part of the version, e.g. 24.10 for 24.10.8. The official branch feeds through 24.10 use IPK. Releases from 25.12 and current snapshots use APK. Check the actual package manager for custom images.

These are standalone, unsigned packages with a statically linked monitor. A package can be shared by multiple branches with the same package format and architecture. All 32-bit x86 builds require SSE2. The two legacy ARC architectures have no Rust Linux target. Old kernels, flash limits and availability of xray-core, rpcd and jsonfilter can further restrict installation. The build checks do not certify physical devices.

Download the matching file and SHA256SUMS.txt from the same release. Compare the output of `sha256sum FILE` with that file's entry. Only after verifying the file and its source, copy it to a lab router and install the single matching package with `opkg install /tmp/FILE.ipk` or `apk add --allow-untrusted /tmp/FILE.apk`. Substitute the actual filename. Keep the service disabled until you have configured Xray and the monitor.

## Wiring

The administrator provides a running Xray with two real outbound tags, node-a and node-b. The following fragment illustrates the names used in the example. Merge carefully into an isolated test configuration. It omits the outbounds themselves. Do not overwrite another application's generated configuration.

```json
{
  "api": {
    "tag": "api",
    "listen": "127.0.0.1:18085",
    "services": ["RoutingService"]
  },
  "inbounds": [
    {"listen":"127.0.0.1","port":18081,"tag":"probe-a","protocol":"socks","settings":{"auth":"noauth","udp":false}},
    {"listen":"127.0.0.1","port":18082,"tag":"probe-b","protocol":"socks","settings":{"auth":"noauth","udp":false}},
    {"listen":"127.0.0.1","port":18083,"tag":"current","protocol":"socks","settings":{"auth":"noauth","udp":false}}
  ],
  "routing": {
    "rules": [
      {"type":"field","inboundTag":["probe-a","current"],"outboundTag":"node-a"},
      {"type":"field","inboundTag":["probe-b"],"outboundTag":"node-b"}
    ]
  }
}
```

TestRoute evaluates a synthetic TCP context. It cannot verify SOCKS port ownership or infer what an unrelated user's connection did. Before trusting a proposal, verify isolation with independent known responders. Bind the real test paths to the intended WAN. V2RayOrbit observes a WAN generation file but does not bind or reroute Xray traffic.

## SDK staging

Use a compatible Linux OpenWrt SDK with xray-core, jsonfilter and rpcd available. For a source build, install the Rust target and matching C cross compiler and linker. The CI workflow shows one build approach. With a matching static binary already built, run from the project root using an unused package destination.

```sh
cargo run --locked --example stage -- target/aarch64-unknown-linux-musl/release/v2rayorbit "$SDK/package/v2rayorbit"
cd "$SDK"
make defconfig
make package/v2rayorbit/compile V=s
```

The [staging tool](../examples/stage.rs) accepts little-endian ARM, AArch64 and x86-64 ELF files without a dynamic interpreter. ARM files must use EABI5. The tool reads their float ABI and stages them as `arm-hard` or `arm-soft`, so a mismatched SDK stops with a missing file. It refuses to overwrite an existing destination. Check the CPU baseline separately. The [release target list](../release/targets.py) is authoritative for supported architectures. The SDK route covers a subset of it, and both routes package the same service files. The [package lab](package-lab.md) tests the installed result.

## Service

The packaged service defaults to disabled. Change the three destination hostnames in /etc/v2rayorbit.json to authorized endpoints. Keep wan_file set to /var/run/v2rayorbit/wan when using the hotplug helper. Select the local netifd interface in /etc/config/v2rayorbit. After validating the configuration on a test device, use the normal init scripts.

```sh
v2rayorbit check /etc/v2rayorbit.json
uci set v2rayorbit.main.interface='wan'
uci set v2rayorbit.main.enabled='1'
uci commit v2rayorbit
/etc/init.d/v2rayorbit enable
/etc/init.d/v2rayorbit start
cat /var/run/v2rayorbit/status.json
ubus call v2rayorbit status
```

A service start invalidates the previous snapshot. Until the monitor publishes again, status may report `no_snapshot`. Runtime permissions are 0700 on the directory and 0600 on new snapshots. The RPC helper reads at most 8,193 bytes to enforce an 8 KiB limit on monitor JSON.

The package reloads rpcd after installation and removal, so the status method appears without a reboot. The monitor grants no web ACL. For status in LuCI, install the [optional package](luci.md). Stop with /etc/init.d/v2rayorbit stop and disable with /etc/init.d/v2rayorbit disable.

After each `uci commit v2rayorbit`, run `reload_config` or start the service again. Setting `enabled` to 0 then stops the monitor and removes its last report. An edit to the JSON file makes the running monitor exit, and procd starts it again with the new file after about five seconds. It cannot start with an invalid file. Correct the file, then start the service again. `start` publishes a new WAN generation and leaves an up-to-date monitor running.

Upgrades keep edited settings. opkg stores the new defaults with an `-opkg` suffix and apk with `.apk-new`. An enabled monitor restarts with the new binary, and a disabled one stays off. Removal stops the monitor and deletes its runtime files. Edited settings stay in /etc.

Verify actual resident memory, transfer volume, flash use and overhead with the installed Xray before relying on any profile.
