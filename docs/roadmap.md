# V2RayOrbit engineering roadmap

**Router development branch** — [PW1 node management](passwall.md) is complete for the offline CLI. Next is PW2, an isolated Xray process and explicit loopback SOCKS endpoint. The numbered monitor phases and release checklist below retain their original scope.

The goal is to detect a failing Xray route on resource-constrained OpenWrt devices, verify a spare and eventually recover safely. The current monitor reports a decision. Only the isolated integration tests can perform a temporary switch.

[Phase 1–5 integration review](audit.md) covers the combined local build, measured performance and open acceptance criteria. Physical hardware and operator actions remain unverified.

**Next on this branch** — Verify the [P7.2](phases/07-release.md#p72-build-and-verify-a-preview) native ARM64 job and [signed manifests](preview.md#signed-manifests) on a fresh hosted run. The [first hosted preview](verification.md#phase-72-hosted-preview) predates those jobs. Phase 6 runs separately. Its results and physical-device evidence remain open for release decisions. Keep [P5.3](phases/05-luci.md#p53-separate-operator-actions) blocked on hardware recovery tests.

| Phase | Current state | Depends on | What closes the phase |
| --- | --- | --- | --- |
| [1. Read-only monitor](phases/01-monitor.md) | Implemented and lab-tested | Stock Xray and two pinned paths | Reproducible routing, bounded probes and privacy tests |
| [2. Reversible trials](phases/02-trials.md) | Complete in the isolated lab | 1 | Fresh decisions, verified traffic, reset and conflict tests |
| [3. Supervised recovery](phases/03-recovery.md) | Complete in the isolated lab and emulated OpenWrt | 2 | Independent recovery after crashes and stale ownership |
| [4. OpenWrt packages and hardware](phases/04-openwrt.md) | Complete in emulated OpenWrt; physical routers unverified | 1 for monitoring, 3 for control | Install, upgrade, removal and resource evidence by target |
| [5. LuCI and operator controls](phases/05-luci.md) | Read-only UI tested on two guest releases, operator actions blocked on hardware | 1 and a working Phase 4 status service | Accurate, permission-limited status and manual control |
| [6. Network and performance validation](phases/06-validation.md) | Separate worktree, evidence pending integration | 1 and 4 for detection, 3 for recovery | Reproducible benchmarks and scoped field results |
| [7. Release and maintenance](phases/07-release.md) | Hosted builds, scans and download checks passed for 19 targets. Preview unsigned. | Evidence from 4–6 for each shipped feature | Repeatable builds, verified assets, rollback and support limits |
| [8. Optional extensions](phases/08-extensions.md) | Deferred proposals | Stable baseline from 7 | Separate evidence and opt-in review for each extension |

## How to schedule work

- Work in numeric order within each plan unless a task explicitly permits independent work. Phase 4 monitor packaging can proceed alongside Phase 3. UI fixtures and benchmark design can proceed before hardware arrives.
- A monitor-only release may omit control. Keep the writer out of that release and identify skipped control tests. Enabling persistent switching requires Phases 2 and 3, hardware recovery evidence and a separate release decision.
- Record outcomes against the tested commit, Xray version, architecture and environment. Distinguish built, emulated, physical-device and field-tested results. A blank cell means unknown. Keep failures visible.
- An agent may finish a software task while the phase stays open for equipment or independent review. Identify the missing test and the next runnable task in the handoff.

## Shared contracts

The [decision contract](../README.md#decision-contract) defines the running monitor. The [OpenWrt guide](openwrt.md) describes the current service. Proposed commands, files and thresholds in later plans are design targets. Add them to user-facing setup instructions only after implementation and testing.

The comparison unit is one active path, one approved spare and the same target under a shared deadline. Keep detection time, verified recovery time and throughput separate. Never infer nationwide availability from a failed check, or universal support from a successful line.
