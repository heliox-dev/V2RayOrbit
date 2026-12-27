# Phase 7 — Release and maintenance

[Roadmap](../roadmap.md) · [Previous phase](06-validation.md) · [Next phase](08-extensions.md)

**State** — P7.2 in progress. The [hosted preview](../verification.md#phase-72-hosted-preview) of monitor-only `0.1.0-alpha.2` passed all 19 builds, both scanners and downloaded asset checks. Six disposable OpenWrt guests passed installation, reboot and removal. Extend the [local preview](../verification.md#phase-72-preview) dependency and license inventory to the hosted targets and establish independent provenance. Record hardware, upgrade and rollback limits before any release decision. Publication remains separate.

**Goal** — Make it possible to identify exactly what was built, which targets passed, which functions are enabled and how to revert a bad installation.

## P7.1 Reconcile the candidate

The original packaging tools still serve the release workflows. The [Rust check](../../examples/release_check.rs) verifies package version parity. Retain all other consumers until Rust fixtures also cover the [packaging contract](../releases.md#packaging-contract).

1. Compare the candidate with the current default branch. Inventory workflow triggers, package formats, CPU mappings, asset names, documented downloads and existing release tests. Preserve working release coverage when integrating this branch.
2. Keep the application, harnesses and repository tooling in Rust. If another branch contains non-Rust packaging tools, inventory every input and output and reproduce their behavior with fixture tests before replacement. Compare archive contents, modes, dependency metadata, package versions, ABI checks and error handling. Retire a legacy tool only after its consumers move.
3. Reconcile [Cargo.toml](../../Cargo.toml), [Cargo.lock](../../Cargo.lock), [OpenWrt metadata](../../openwrt/v2rayorbit/Makefile) and the [changelog](../../CHANGELOG.md). Document how prereleases sort for each package manager. Verify the binary version against the proposed tag and refuse a mismatch.
4. State the release scope explicitly. A monitor-only build must contain no operational writer. Include LuCI or control only when their own gates pass. Keep the service disabled on clean installs.

## P7.2 Build and verify a preview

Run the [checks](../../AGENTS.md#verification) from a clean checkout and build the selected target matrix with pinned inputs. Separate read-only build jobs from publishing. Test Linux binaries natively or in the matching emulator. For Windows artifacts, record the PE machine and whether the executable ran. Verify package contents, installed paths, file permissions, hooks and post-install state in isolated environments.

Produce a source archive, a target-to-asset table, checksums, a dependency inventory, license notices and release notes. Include the commit, toolchain, exact supported and unverified targets, minimum CPU requirements, configuration changes and known limitations. Document the signature or provenance method and mark unsigned packages clearly. A checksum alone cannot authenticate its own source.

Unpack the final assets into empty directories. Compare them with the manifest, check hashes and run the installed configuration check. Reject unexpected files, keys, private config, duplicate asset names, unmapped targets and missing packages. Test a deliberate checksum mismatch and a missing target. Preview jobs must leave public releases untouched.

## P7.3 Publish and maintain

After an authorized release decision, verify the tag points to the tested commit. Upload to a draft, compare remote filenames and digests against the approved manifest, then publish the correct release type. Retain the successful build and test links. A retry may resume a matching draft. Stop on a conflicting tag or an already published version.

Triage reports using the [issue template](../../.github/ISSUE_TEMPLATE/bug.md). Reproduce with synthetic inputs. Track affected versions and architectures. Treat dependency and Xray upgrades as separate changes with explicit wire compatibility tests.

## Exit and rollback

Verify a fresh download, installation, upgrade and rollback on each claimed device class. Publish unsupported combinations alongside tested ones. For a regression, document affected assets, stop further rollout, direct users to the last tested version and issue a new version after repair. Preserve published tags and checksums. A successful CI run alone does not close this phase.
