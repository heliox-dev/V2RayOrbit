# Publishing V2RayOrbit

[Release Windows and OpenWrt](https://github.com/heliox-dev/V2RayOrbit/actions/workflows/release.yml) runs a preview when the release scripts or workflows change on main or a `build/**` branch. Choose **Run workflow** on a branch for a manual preview. Download the combined `release-files` artifact within seven days.

## Publish a version

1. Update the package version in Cargo.toml, refresh Cargo.lock with Cargo and commit both. Use a numeric version like `1.2.3` or a numbered `alpha`, `beta` or `rc` prerelease such as `1.2.3-rc.2`.
2. After tests pass, push a matching Git tag, optionally prefixed with `v`. For example, for version `1.2.3` run `git tag v1.2.3` and `git push origin v1.2.3`. Pushing a tag starts the build even if the workflow files did not change.
3. The workflow checks the tag and Rust tests, builds the full matrix and prepares all assets. Only the final job has write access. It verifies the tag commit, uploads to a draft, compares the uploaded file list and publishes. A version containing a hyphen becomes a GitHub pre-release.

On a failed job, inspect the logs and re-run the failed jobs for a transient failure. The publisher can resume a matching draft. It refuses to modify a published release. Never move a published tag.

## Malware checks

The Windows jobs update Defender and check each executable before the CLI smoke test and upload. ClamAV scans the release directory before packaging artifacts are uploaded. A separate Windows job checks the final ZIP hashes against the manifest and scans each ZIP and its extracted executable. Publication requires all checks to succeed. A detection, scanner error, missing sample or stale Defender definitions stops publication.

The original v0.1.0-alpha.1 Windows x64 ZIP was reported as Trojan:Script/Wacatac.B!ml during download. Avoid running that archive while the report is unresolved. Its SHA-256 is blocked from republication. The manual **Check published Windows archive** workflow rescans the original public ZIP by its pinned digest without running it. On-demand CI scans cannot rule out a download-time alert. Keep detected files quarantined and seek a vendor review.

## How to maintain the matrix

- [targets.py](../release/targets.py) groups package architecture names by compatible CPU baseline. [cross.py](../release/cross.py) checks pinned OpenWrt compiler hashes, rebuilds Rust's standard library for musl, rejects dynamic ELF files and runs the CLI configuration check natively or in QEMU. Windows x86 and x64 run the same check. Windows ARM64 is cross-compiled and checked for the correct PE machine type.
- [package.py](../release/package.py) reads the [official release feeds](https://downloads.openwrt.org/releases/) and [snapshot feed](https://downloads.openwrt.org/snapshots/packages/). A single file is built for each distinct package format and architecture. The published table maps each branch to those files. These are userspace packages without kernel modules. Older releases can still lack the needed dependencies or kernel features.
- Unknown architectures or missing feeds stop packaging for review. ARC is recorded as unavailable. i386 packages check for SSE2 during installation. Verify the CPU, endianness and float ABI when adding a new mapping. Update the compiler version, archive naming and SHA-256 values together.
- Run `python3 -m unittest discover -s release` from the repository root. The APK test also runs inside Alpine with apk-tools v3. Release builds reuse the service definitions and keep the service disabled by default. The install and removal scripts in package.py mirror the ones the OpenWrt SDK generates. Compare them with a fresh SDK package when adding an OpenWrt release, then run the [package lab](package-lab.md).
