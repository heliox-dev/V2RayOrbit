# LuCI status

Open **Services → V2RayOrbit** in an authenticated LuCI session. The last report explains why a spare was proposed or withheld. Check the observation age and manual lock first. An empty view can mean that the monitor is disabled or has yet to publish its first snapshot. Compare with `ubus call v2rayorbit status` on the router.

## Installation and removal

Install and configure the [monitor](openwrt.md#service) and LuCI first. The optional [luci-app-v2rayorbit](../openwrt/luci-app-v2rayorbit/Makefile) package depends on `luci-base` and `v2rayorbit`. The monitor has no UI dependency. Installing this view leaves the monitor's enable setting unchanged.

After [staging the monitor](openwrt.md#sdk-staging), run the following from the source root with the same SDK. Use an unused package destination.

```sh
test ! -e "$SDK/package/luci-app-v2rayorbit" &&
  cp -R openwrt/luci-app-v2rayorbit "$SDK/package/" &&
  make -C "$SDK" defconfig &&
  make -C "$SDK" package/luci-app-v2rayorbit/compile V=s
```

Install the package built for your release from a trusted source. The local lab builds have no trusted release signature. The APK command below accepts an untrusted local file and is for an isolated test guest only. Verify its digest before installing. Use only the command for your package manager.

| Firmware tested | Install from a local file | Remove the view |
| --- | --- | --- |
| 24.10.5 | `opkg install /tmp/luci-app-v2rayorbit_1.0.0-r1_all.ipk` | `opkg remove luci-app-v2rayorbit` |
| 25.12.1 | `apk add --allow-untrusted /tmp/luci-app-v2rayorbit-1.0.0-r1.apk` | `apk del luci-app-v2rayorbit` |

The package reloads rpcd and clears the LuCI menu cache. Allow rpcd to restart, sign in again and reload LuCI. A restricted account needs its normal LuCI permissions and the **read** group `luci-app-v2rayorbit`. The [ACL](../openwrt/luci-app-v2rayorbit/files/acl.json) grants only the `status` method on `v2rayorbit`. A viewer can inspect the complete RPC response including the proposed outbound tag. Use opaque tags and grant access only to trusted administrators.

Removal deletes the menu, view, stylesheet and read group. Reload LuCI and check the CLI and local ubus service independently. Other grants, including wildcard administration rights, remain in effect.

## Reading the evidence

- The [CLI reasons](../README.md#reading-a-report) drive the headline. Active and Spare name the configured probes. Neither identifies a user's actual connection. Host 1 through Host 3 follow the configured destination order.
- Routine samples can have different host indices. Only paired checks of the same host contribute votes. Each of two rounds needs two failed active checks matched with verified spare responses. Unknown samples and unattempted pairs contribute no votes. A verified response means HTTPS 204. Timing includes the proxy and TLS handshake through receipt of HTTP headers.
- A proposal lasts ten seconds from the report timestamp. Keep router and browser clocks synchronized. A future timestamp or a backwards browser clock makes time unavailable. Clock skew can still distort apparent age. The page uses elapsed time between updates and expires proposals while an RPC is pending. Never act on an old report.
- Refresh reads the saved report. Polls start five seconds after a successful read and back off to 10, 20, 40 and then 60 seconds after failures. One request can be pending. Hiding the tab clears the view and stops new polls. Returning discards any late response and requests fresh status. No snapshots go to browser storage.

## Display contract

`v2rayorbit status` over ubus returns the [monitor report](../src/monitor.rs) or `{"reason":"no_snapshot"}`. Version 1 adds four fields to the original report.

| Field | Meaning |
| --- | --- |
| `schema_version` | Integer 1 |
| `manual_lock` | Configured lock at observation time |
| `duration_ms` | Monotonic cycle duration before publication, rounded down to milliseconds |
| `requests_remaining` | Unspent HTTP attempts in the monitor's current 24-hour budget window |

The page accepts the original unversioned report. Missing counters and lock state appear as unknown unless the reason itself establishes a manual lock. Observatory hints may be absent. Unknown fields, invalid samples, unsupported versions and malformed proposals clear the evidence. The view accepts up to two rounds, three pairs per round, two samples per pair and a proposal tag of at most 64 ASCII tag characters. Only fixed labels and validated numbers reach the page. A report never authorizes a change. The view rejects gaps in attempted pairs, extra pairs after a majority, impossible lock states and counters below the number of visible attempts. Repeated reads of identical evidence preserve the current table and update its age.

## Reproduce the checks

The [Rust tests](../tests/luci/reports.rs) regenerate all 12 serialized reports in memory and compare them to the checked-in fixtures. To update after an intentional contract change, set `ORBIT_UPDATE_FIXTURES=1` for the fixture test and review the diff. The [browser test](../tests/luci/browser.cjs) uses a controlled RPC adapter with the real view and stylesheet. Use Node.js 20 or newer with Chrome installed.

```sh
cargo test --locked --bin v2rayorbit reports
deps="$(mktemp -d)"
npm install --prefix "$deps" --ignore-scripts --no-audit --no-fund playwright-core@1.66.1
NODE_PATH="$deps/node_modules" node tests/luci/browser.cjs
```

On an **isolated disposable guest only**, copy [acl.sh](../tests/luci/acl.sh) to `/tmp/acl.sh`. The test commits two temporary rpcd logins, reloads rpcd, checks HTTP access through loopback and removes the logins on exit. Use a stock configuration with no other administrator working on it. Run `ORBIT_TEST_DISPOSABLE=1 sh /tmp/acl.sh installed` with the view installed. Remove only the UI package, confirm local ubus still works and repeat with `removed`. Discard the guest afterwards. See the [recorded results](verification.md#phase-5-luci).
