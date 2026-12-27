# Publishing V2RayOrbit

[Release Windows and OpenWrt](https://github.com/heliox-dev/V2RayOrbit/actions/workflows/release.yml) runs a preview when the release scripts or workflows change on main or a `build/**` branch. Choose **Run workflow** on a branch for a manual preview. Download the combined `release-files` artifact within seven days.

## Phase 7 candidate

`0.1.0-alpha.2` is a monitor-only candidate with a [verified hosted preview](verification.md#phase-72-hosted-preview). The existing `v0.1.0-alpha.1` tag stays at `93a566e`. The monitor supports `check`, `once` and `watch`. Both OpenWrt package formats carry the same disabled service and read-only status endpoint. The release excludes LuCI, the lab writer and recovery workers. Phase 6 validation is separate. See the [local checks and remaining gaps](verification.md#phase-7-candidate).

For previews with provenance, [verify both signed manifests](preview.md#signed-manifests). The Windows ARM64 job runs the scanned ZIP on a native runner. The signature covers the manifests and their listed digests. The packages themselves remain unsigned.

Run the following on a trusted local build from the repository root. On Windows append `.exe` to the monitor path.

```sh
cargo build --locked --release --bin v2rayorbit
cargo run --locked --example release_check -- target/release/v2rayorbit v0.1.0-alpha.2
```

The [Rust check](../examples/release_check.rs) requires the exact Cargo version, with one optional leading `v` on a tag. It compares the first changelog entry and the SDK recipe, executes the monitor's `--version` and prints the IPK and APK versions. Omitting the tag checks a branch preview. Cargo enforces the lockfile with `--locked`. The release workflow compares the Rust output with the current packager before building the matrix.

| Version source | Candidate | Ordering |
| --- | --- | --- |
| Cargo | `0.1.0-alpha.2` | Numeric major, minor and patch, optionally followed by `alpha.N`, `beta.N` or `rc.N` after a hyphen |
| opkg | `0.1.0~alpha2-1` | The tilde puts the prerelease before the final version. Only the download filename replaces it with a hyphen. The 24.10 SDK uses revision `-r1`. |
| apk | `0.1.0_alpha2-r1` | The underscore introduces a prerelease suffix. The package revision follows `-r`. |

Both managers ordered alpha1, alpha2, alpha10, beta1, rc1 and final in that order for the same base version. An older SDK build labelled `0.1.0` sorts after this candidate. Back up the two configuration files before testing removal and reinstallation in a guest.

## Release automation inventory

The integration at `6cb3b6e` includes the GitHub default branch [main at 5f66c46](https://github.com/heliox-dev/V2RayOrbit/commit/5f66c464ef3b10727d134241c530514583dbd84a) and the reviewed Phase 1–5 tree. It retains the full release matrix and scans. The reviewed installer adds IPK parent directories, SDK lifecycle scripts and APK config tracking. It replaces the standalone prerm and drops the retired translation from Windows archives.

| Workflow | Trigger and result |
| --- | --- |
| [CI](../.github/workflows/ci.yml) and [LuCI](../.github/workflows/luci.yml) | Push, pull request or manual run. Rust, local Xray, three SDK staging builds and a separate browser test. |
| [Build binaries](../.github/workflows/build-binaries.yml) | Called by the release workflow or run manually. Builds 16 Linux baselines and three Windows executables. |
| [Release](../.github/workflows/release.yml) | Changes to either release workflow or `release/**` on `main` or `build/**`, manual dispatch or a numeric tag push with an optional `v`. Manual runs remain previews even on a tag. Only a tag push can reach the publisher. |
| [Recheck](../.github/workflows/recheck.yml) | Manual scans of the blocked alpha.1 archive. No launch or upload. |

### Packaging contract

Keep the existing consumers until a Rust replacement passes fixture comparisons. The [matrix](../release/targets.py) is the authoritative list of all 50 package names, toolchain hashes, boards, Rust targets and emulator mappings. The following table describes build coverage. Hardware support requires separate evidence.

| Input | Output and constraints |
| --- | --- |
| [Cross builder](../release/cross.py), baseline, locked source, nightly 2026-12-15 with rust-src, OpenWrt 25.12.1 GCC 14.3.0 archive | One stripped static ELF in `bin/BASELINE`. Baselines are x64, x86, arm64, armhf, armv5, armv4, armeb, mips, mipsel, mips64, mips64el, ppc, ppcspe, ppc64, riscv64 and loong64. Check the compiler digest, reject INTERP and DYNAMIC, run the configuration check before and after stripping natively or in QEMU. Preserve target-specific endianness, ISA and float ABI. |
| Windows MSVC binaries `bin/windows-ARCH.exe` | `V2RayOrbit-0.1.0-alpha.2-windows-ARCH.zip` for x86, x64, arm64. Check PE machine 0x014c, 0x8664 or 0xaa64 respectively. Include the CLI, example, README, LICENSE, SECURITY and OpenWrt, release and verification guides. The Windows ARM64 runner checks the scanned ZIP after cross-compilation. |
| [Packager](../release/package.py), Cargo version, OpenWrt release and snapshot feed indexes, baseline binaries | One unsigned package per format and mapped architecture. For example, `v2rayorbit_0.1.0-alpha2-1_x86_64.ipk` through 24.10 and `v2rayorbit-x86_64-0.1.0_alpha2-r1.apk` from 25.12 and on snapshots. Missing feeds, missing targets and unknown CPUs stop packaging. Both ARC names stay unavailable. |
| Example JSON, [service files](../openwrt/v2rayorbit/files), [SSE2 guard](../release/sse2) | Install the CLI, init script and rpcd plugin with mode 0755. Install UCI, JSON and iface hook with mode 0644. Set `wan_file` to `/var/run/v2rayorbit/wan`. Preserve both conffiles, dependencies on xray-core, rpcd and jsonfilter, install/upgrade/removal hooks and the i386 SSE2 checks. Verify APKs with apk-tools v3. |
| Package and ZIP filenames and bytes | `OpenWrt.md` maps each branch and architecture to its file or limitation. `SHA256SUMS.txt` covers the table and all packages and ZIPs. [Defender](../release/scan.ps1) and ClamAV must pass. These hashes alone cannot authenticate a download. |

[Existing fixtures](../release/test_package.py) cover package versions, target overlap, feed handling, APK hooks and IPK contents. [Alpine tests](../release/test_apk.py) build three APK fixtures. The [preview verifier](preview.md) checks the pinned feed plan, asset list, table and SHA-256 manifest. The local four-target build is separate from the full hosted release. The existing publisher compares remote filenames only. P7.3 still needs to compare remote digests before publishing a draft.

## Publish a version

1. Update Cargo.toml, regenerate Cargo.lock with Cargo, match the OpenWrt recipe and first changelog heading, and run the candidate checks.
2. Only after an authorized release decision and the [Phase 7 checks](phases/07-release.md), push a matching tag on the tested commit. A matching tag push starts publication even if the workflow files did not change.
3. The workflow checks the tag and Rust tests, builds the full matrix and prepares all assets. Only the final job has write access. It verifies the tag commit, uploads to a draft, compares the uploaded file list and publishes. A version containing a hyphen becomes a GitHub pre-release.

On a failed job, inspect the logs and re-run the failed jobs for a transient failure. The publisher can resume a matching draft. It refuses to modify a published release. Never move a published tag.

## Malware checks

The Windows jobs update Defender and check each executable before the CLI smoke test and upload. ClamAV scans the release directory before packaging artifacts are uploaded. A separate Windows job checks the final ZIP hashes against the manifest and scans each ZIP and its extracted executable. Publication requires all checks to succeed. A detection, scanner error, missing sample or stale Defender definitions stops publication.

The original v0.1.0-alpha.1 Windows x64 ZIP was reported as Trojan:Script/Wacatac.B!ml during download. Avoid running that archive while the report is unresolved. Its SHA-256 is blocked from republication. The manual **Check published Windows archive** workflow rescans the original public ZIP by its pinned digest without running it. On-demand CI scans cannot rule out a download-time alert. Keep detected files quarantined and seek a vendor review.

## How to maintain the matrix

- [targets.py](../release/targets.py) groups package architecture names by compatible CPU baseline. [cross.py](../release/cross.py) checks pinned OpenWrt compiler hashes, rebuilds Rust's standard library for musl, rejects dynamic ELF files and runs the CLI configuration check natively or in QEMU. Windows x86 and x64 run the same check. Windows ARM64 is cross-compiled, checked for the correct PE machine type and executed on a separate ARM64 runner.
- [package.py](../release/package.py) reads the [pinned feed list](../release/feeds.json). Use the [refresh procedure](preview.md#full-matrix) to compare the [official release feeds](https://downloads.openwrt.org/releases/) and [snapshot feed](https://downloads.openwrt.org/snapshots/packages/). Each distinct format and architecture gets one package. Older releases can still lack dependencies or required kernel features.
- Unknown architectures or missing feeds stop packaging for review. ARC is recorded as unavailable. i386 packages check for SSE2 during installation. Verify the CPU, endianness and float ABI when adding a new mapping. Update the compiler version, archive naming and SHA-256 values together.
- Run `python3 -m unittest discover -s release` from the repository root. The APK test also runs inside Alpine with apk-tools v3. Release builds reuse the service definitions and keep the service disabled by default. The install and removal scripts in package.py mirror the ones the OpenWrt SDK generates. Compare them with a fresh SDK package when adding an OpenWrt release, then run the [package lab](package-lab.md).
