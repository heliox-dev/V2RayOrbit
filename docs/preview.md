# Verify a Phase 7 preview

[Phase plan](phases/07-release.md) · [Hosted results](verification.md#phase-72-hosted-preview) · [Local results](verification.md#phase-72-preview) · [Release contract](releases.md#packaging-contract)

Use a clean checkout for the monitor and a separate output directory. Neither check below pushes a tag, creates a draft or uploads a release.

## Full matrix

### Signed manifests

The P7.2 workflow for pushes to `build/phase7-preview` signs both checksum manifests after Defender and native Windows ARM64 validation. It uses a separate job with no checkout and no release permissions. Packages remain unsigned by opkg, apk and Authenticode. Verify the GitHub build attestation before installing anything. For an older run without attestations, use the historical verification record only.

Download `release-files`, `preview-evidence` and `provenance` from the same successful run into separate empty directories. Use the reviewed 40-character commit as `SHA` and the downloaded JSON bundle path as `BUNDLE`. From their parent directory run the following in Bash with GitHub CLI.

```sh
set -eu
repo=heliox-dev/V2RayOrbit
for manifest in release-files/SHA256SUMS.txt preview-evidence/EVIDENCE.sha256
do
  gh attestation verify "$manifest" --repo "$repo" --bundle "$BUNDLE" \
    --signer-workflow "$repo/.github/workflows/release.yml" \
    --source-digest "$SHA" --source-ref refs/heads/build/phase7-preview
  (cd "$(dirname "$manifest")" && sha256sum --strict -c "$(basename "$manifest")")
done
```

The evidence archive includes the Git source, changelog, feed snapshot, project license, Cargo notices and Rust library notices for the inventory toolchain and pinned Linux nightly. `TARGETS.json` maps each build to its Rust base target. `DEPENDENCIES.json` records Cargo resolution by base target, including build and test dependencies. See `release/cross.py` in the source archive for the six custom target overrides. This inventory excludes toolchain internals, OS libraries and separately installed services from the crate counts. The package runtime requires Xray, rpcd and jsonfilter.

### Package verification

Match the workflow's head commit and branch to the [verification record](verification.md#phase-72-hosted-preview). Check the package and scan jobs succeeded and publication was skipped. Compare the downloaded `release-files.zip` SHA-256 with the artifact digest for that run before unpacking it into an empty `dist` directory. Run the checks below from the tested commit. A later documentation commit can change files included in the Windows ZIPs.

The [feed snapshot](../release/feeds.json) records the package format and sorted package architectures for eight release branches and the snapshot feed, collected on 2026-12-27. Its SHA-256 is `5d8a3ce3fcec82648379ea318a3b14045836e3652af726add4391f3224b6892e`. It pins the branch and CPU list. The [cross builder](../release/targets.py) separately pins the compiler archives. Guest Xray packages are resolved by each guest's feed.

The existing release workflow builds from that file without downloading a new index. The [Rust verifier](../examples/preview/main.rs) reconstructs the table and filenames from the pinned input and Cargo version. It expects exactly 86 package files, three Windows ZIPs, OpenWrt.md and SHA256SUMS.txt. The full check covers names, branch mappings and digests. It needs separate package content, installation and execution tests.

```sh
cargo test --locked --example preview
cargo run --locked --example preview -- verify-full dist
```

To review new feeds, run the existing discovery code from the repository root with Python 3.11+ and curl. Save the output separately.

```sh
PYTHONPATH=release python3 -c 'import json, package; print(json.dumps(package.feeds(), indent=2))' > ../proposed-feeds.json
diff -u release/feeds.json ../proposed-feeds.json
```

Review each new or removed name against the board, ABI, compiler and QEMU model. After review update the snapshot, digest, expected counts and tests together. Never silently map a new CPU to a similar spelling.

## Four-target lab preview

The local preview uses one Windows GNU build and three musl builds. It has a separate file list and cannot pass the full check. Use the clean candidate checkout as `SOURCE`, a directory of original executable files as `BIN` and an empty directory as `OUT`. Keep them separate. Use the current branch for the preview tool.

1. In `SOURCE`, run the [standard checks](../AGENTS.md#verification) and build the locked release binary for each target below. Keep the executable names shown in `BIN`. Record the Rust and C toolchain versions and the commit. Keep the Cargo registry sources and Rust documentation installed for offline notice generation.
2. Run `git archive --format=tar.gz --prefix=V2RayOrbit-0.1.0-alpha.2/ -o "$OUT/V2RayOrbit-0.1.0-alpha.2-source.tar.gz" HEAD` from `SOURCE`. Build the x64 ZIP and the six packages with the [existing packager](../release/package.py) using the exact names below. Build APKs on Linux with apk-tools v3.
3. In fresh directories, run `apk --allow-untrusted verify` on each unsigned APK and `apk --allow-untrusted extract` from an empty directory. Compare the extracted `etc` and `usr` trees against the matching IPK's data.tar.gz. Inspect the three extra package records under `lib/apk/packages`. Compare the extracted binaries to `BIN`. Execute the [guest tests](package-lab.md) on the final files.
4. Scan the Windows archive and executable, verify the PE machine and run the example from the extracted directory. Prepare the metadata with the commands below. The lab inspector uses libarchive's `bsdtar` on Unix or the built-in `tar.exe` on Windows. It compares the Git archive, Windows ZIP and IPK entries to the clean source and binaries. APK verification remains a separate guest step.
5. Write RELEASE.md with the exact results, unresolved cases and rollback limits. Seal the directory only after checking its contents. Keep the checksum manifest separately for comparison. Unpack a copy of the final bundle and run the last command again.

| Rust target | BIN filename | Guest or host |
| --- | --- | --- |
| x86_64-pc-windows-gnu | windows-x64.exe | Windows x64, PE 0x8664 |
| x86_64-unknown-linux-musl | x86_64 | x86-64 |
| aarch64-unknown-linux-musl | aarch64_generic | armsr ARMv8 |
| armv7-unknown-linux-musleabihf | arm_cortex-a15_neon-vfpv4 | armsr ARMv7, hard float |

The ZIP is `V2RayOrbit-0.1.0-alpha.2-windows-x64.zip`. Substitute the exact CPU name from the table in `v2rayorbit_0.1.0-alpha2-1_CPU.ipk` for 24.10 and `v2rayorbit-CPU-0.1.0_alpha2-r1.apk` for 25.12.

```sh
cargo run --locked --example preview -- prepare-lab "$OUT" "$SOURCE" "$BIN"
# Add RELEASE.md after the guest checks.
cargo run --locked --example preview -- seal-lab "$OUT"
cargo run --locked --example preview -- verify-lab "$OUT"
```

The [inventory](../examples/preview/inventory.rs) includes build and test dependencies for each target. Cargo.lock supplies the registry checksums. The package list is broader than the linked runtime. The manifest checks integrity against the supplied hashes. Keep independent provenance evidence before considering any public release.
