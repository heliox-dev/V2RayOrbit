# Working on V2RayOrbit

Start with the [roadmap](docs/roadmap.md). Each linked plan has task IDs, dependencies, tests and a completion rule. For a general request to continue development, start with the first open task in the active phase. For a bug, reproduce it first and use the relevant plan to select regression tests.

## Before editing

1. Run `git status --short --branch`, `git worktree list` and `git log -3 --oneline`. Identify the actual base commit and inspect any changes in the files you intend to edit. Keep unrelated worktrees and local changes intact.
2. Read [the monitor contract](README.md#decision-contract), [security guidance](SECURITY.md) and the selected phase. Trace the relevant code before assuming the plan describes shipped behavior.
3. State the task ID, expected behavior, failure case and verification method. Keep a change small enough to test and revert independently. If hardware is missing, run the available tests and record the missing evidence.
4. Use English for project text, names, diagnostics, documentation and tests. Use Rust for controller logic, project tooling and test fixtures. Keep OpenWrt service hooks in POSIX shell and packaging in Make. Xray-core is the only proxy engine.

## Code map

| Concern | Files to inspect | First check |
| --- | --- | --- |
| CLI and report publication | [main](src/main.rs), [config](src/config.rs), [example](examples/monitor.json) | Validate the example and reject invalid inputs without printing them. |
| Scheduling and decisions | [monitor](src/monitor.rs), [policy](src/policy.rs), [unit tests](src/tests.rs) | Replay a passing case and a veto with the same samples. |
| Network observations | [probe](src/probe.rs), [Xray reader](src/xray.rs) | Verify both pinned cores and both responders. |
| Experimental control | [trial policy](src/failover.rs), [lab adapter](tests/support/trial.rs) | Check the selected target, real traffic and reset separately. |
| Supervised recovery | [policy](src/recovery.rs), [workers](tests/support/recovery/worker.rs), [supervisor](tests/support/recovery/supervisor.rs) | Run the [recovery lab](docs/recovery-lab.md) and verify ownership, guard restart and the next request. |
| Test environment | [integration test](tests/xray_lab.rs), [fixtures](tests/support/mod.rs) | Use the child Xray process created by the test. |
| OpenWrt | [staging](examples/stage.rs), [recipe](openwrt/v2rayorbit/Makefile), [hooks](openwrt/v2rayorbit/files) | Stage into a new directory and check disabled defaults. |
| Installed package | [release packager](release/package.py), [target list](release/targets.py), [guest test](tests/support/service.rs) | Run the [package lab](docs/package-lab.md) after changing hooks, packaging or the recipe. |
| Preview | [pinned feeds](release/feeds.json), [verifier](examples/preview/main.rs), [instructions](docs/preview.md) | Run `cargo test --locked --example preview`. Check the expected matrix independently of the files supplied. |

## Invariants

- The installed `check`, `once` and `watch` commands are read-only toward Xray. The trial writer belongs to the disposable test environment. Keep runtime control out of the default binary.
- Bind administrative traffic to loopback. Keep the two pinned probe routes independent. Use verified TLS, remote SOCKS DNS, HTTP 204, no redirects and bounded timeouts. Never turn missing samples into failures or count Observatory hints as votes.
- Preserve the two-round rule, generation checks, manual selection and request budget. A report file is diagnostic data. Never replay it as an instruction to switch.
- Preserve administrator-owned Xray, DNS and firewall settings. Never introduce a direct fallback for a proxy-only group. Protect user traffic and existing sessions from test changes.
- Use reserved test names and temporary credentials. Exclude real endpoints, addresses, tokens, private keys, subscriptions, raw traffic, production configurations and persistent device identifiers from commits, logs and issue reports.
- Keep generated packages and build outputs outside tracked source. Review dependency and lockfile changes together. Do not edit the lockfile by hand.

## Verification

Run the following from the repository root with stable Rust, a C compiler and the locked dependencies. The [CI workflow](.github/workflows/ci.yml) defines the pinned Xray versions. For documentation-only edits, check links, examples and the staged diff. For Rust and automation changes, run the applicable checks below.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo run --locked -- check examples/monitor.json
git diff --check
git diff --cached --check
```

The external integration tests are ignored in the ordinary suite. Run `loopback` and `supervised_recovery` explicitly for probe, policy, lifecycle, Xray, TLS or lab changes. Supply an absolute executable path for each version, one run at a time. OpenSSL 3 generates ephemeral certificates. See the [Windows instructions](README.md#reproduce-the-local-lab).

```sh
XRAY_BIN=/absolute/path/to/xray cargo test --locked --test xray_lab -- --ignored --skip installed_service --nocapture
```

For OpenWrt changes, also run the following in a POSIX shell and follow [SDK staging](docs/openwrt.md#sdk-staging). A successful syntax check covers only parsing.

```sh
for f in init iface rpc; do sh -n "openwrt/v2rayorbit/files/$f" || exit 1; done
test "$(sh openwrt/v2rayorbit/files/rpc list)" = '{"status":{}}'
```

## Handoff

Update the task status and [verification record](docs/verification.md) when evidence changes. Link the commit or run that produced each result. Keep the roadmap and plan in agreement. Only mark a phase complete when its exit criteria are met.

Use this short structure in the change description.

```text
Task and base commit
Behavior before and after
Files and public contracts changed
Checks run, versions and outcomes
Skipped checks and missing equipment
Remaining risk and rollback
Next task ID and prerequisites
```

Keep branch commits, remote publication, release tags and deployment distinct. Report exactly which occurred.
