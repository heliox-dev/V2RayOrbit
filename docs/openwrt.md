# OpenWrt integration

Use a lab device and an SDK matching its OpenWrt branch and CPU ABI. The Rust staging tool prepares a package directory for the SDK. It does not install software on the router. Physical device validation remains open.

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

The [staging tool](../examples/stage.rs) accepts little-endian ARM, AArch64 and x86-64 ELF files without a dynamic interpreter. It refuses to overwrite an existing destination. Check the CPU baseline and ABI separately. The ARMv7 target in this branch's CI requires hard-float support.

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

rpcd discovers the executable plugin when loaded. The monitor alone grants no web ACL. If it has not been discovered, use the snapshot file. For a read-only page under **Services → V2RayOrbit**, install the [optional LuCI package](luci.md).

Stop with /etc/init.d/v2rayorbit stop and disable with /etc/init.d/v2rayorbit disable. Restart the monitor when editing JSON. Verify actual resident memory, transfer volume, flash use and overhead with the installed Xray before relying on any profile.
