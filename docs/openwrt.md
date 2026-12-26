# OpenWrt integration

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

The optional SDK example only accepts little-endian ARM, AArch64 and x86-64 ELF binaries without dynamic interpreters. Match the CPU and ABI separately. The automated release uses a separate [cross-build matrix](../release/targets.py) and packages the same service files directly.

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

rpcd discovers the executable plugin when loaded. No web ACL is granted. If it has not been discovered, use the snapshot file. Stop with /etc/init.d/v2rayorbit stop and disable with /etc/init.d/v2rayorbit disable. Restart the monitor when editing JSON. Verify actual resident memory, transfer volume, flash use and overhead with the installed Xray before relying on any profile.
