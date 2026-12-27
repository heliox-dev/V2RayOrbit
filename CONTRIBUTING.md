# Contributing

Start with a small reproducible case. Include a deterministic regression test when changing routing decisions. Keep experimental work behind opt-in settings. Never commit production Xray files or live addresses.

Write documentation, diagnostics and code comments in English. Pick a task from the [roadmap](docs/roadmap.md) and follow the [verification commands](AGENTS.md#verification). Keep the names and field numbers in `src/xray.rs` aligned with both pinned Xray versions.

Hardware reports should identify router model, OpenWrt build, CPU architecture, RAM tier, monitor version, Xray version, access type, observation duration and counts of false proposals. Share only aggregated measurements. Label simulated, hardware and field observations separately.

Contributions are accepted under Apache-2.0. Keep third-party notices when redistributing binaries.
