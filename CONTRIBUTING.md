# Contributing

Start with a small reproducible case. Include a deterministic regression test when changing routing decisions. Keep experimental work behind opt-in settings. Never commit production Xray files or live addresses.

Run `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` and the loopback lab described in the README. Check both Xray versions when touching protobuf fields. Keep the names and field numbers in src/xray.rs aligned with upstream.

Hardware reports should identify router model, OpenWrt build, CPU architecture, RAM tier, monitor version, Xray version, access type, observation duration and counts of false proposals. Share only aggregated measurements. Label simulated, hardware and field observations separately.

Contributions are accepted under Apache-2.0. Keep third-party notices when redistributing binaries.
