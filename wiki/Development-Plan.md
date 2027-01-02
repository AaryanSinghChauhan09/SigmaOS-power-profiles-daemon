# SigmaOS-power-profiles-daemon — Development Plan

> **Last Updated:** 2027-01-02 · **Domain:** Init System & Service Supervision · **Maturity:** `Beta`

## 1. Current State & Contract

- **Description:** Power profile daemon: power-saver/balanced/performance profiles via platform_profile or cpufreq, turbo boost control, governor management, AC/battery/thermal triggers with dwell hysteresis
- **Language / Scope:** `Rust` (5 source files, 902 non-empty LOC, 1 test files)
- **Provides:** `power-profiles`, `power-profile-cli`, `cpu-boost-control`, `cpufreq-governors`, `power-triggers`
- **Depends On:** None declared
- **Test Evidence:** 19 tests green; e2e verified on live host (intel_pstate: boost status, governor list, profile detect, trigger mapping)

## 2. Open-Source OS Parity Benchmarks

External distributions are referenced strictly as engineering benchmarks; shipped `SigmaOS-power-profiles-daemon` code and docs remain 100% SigmaOS-branded (`GPL-3.0-or-later`).

- **Fleet Domain Benchmarks:** Devuan init-freedom, systemd unit/socket activation, OpenRC dependency graphs, runit/s6 lightweight supervision, FreeBSD rc.d.
- **Debian / Stable Baseline:** Debian `systemd` / `sysvinit` / Devuan `openrc`/`runit` unit separation and `policy-rc.d` discipline
- **Cross-Distro Inspiration:** Linux Mint desktop session service readiness, non-blocking startup, and clear service diagnostics
- **Domain Engineering Rule:** Keep unit mechanism separate from policy; avoid PID-1 lock-in and test cyclic dependency rejection.

## 3. Phased Development Roadmap

### Phase 1 — Active Milestone
- D-Bus API surface, persistent profile state, battery/AC notifier integration

### Phase 2 — Open-Source OS Parity & Hardening
- Ensure unit/service lifecycle transitions are covered by isolated AAA tests.
- Verify dependency ordering and cyclic-graph rejection tests pass.
- Document swappable init integration in `STATUS.md` and `wiki/`.

### Phase 3 — Fleet Integration & Release Readiness
- Keep `COMPONENT.toml` (`provides`/`depends_on`) and `tools-sigmaos.sh` synced with `SigmaOS/COMPONENTS.toml`.
- Maintain AAA + FIRST unit and `tests/` CLI integration tests (including deterministic failure-path tests).
- Sync `STATUS.md`, `CHANGELOG.md`, and `wiki/` to `origin/main` and `<repo>.wiki.git`.

## 4. Verification Gate

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo build
cargo test
```

## 5. See Also

- [Home](Home.md)
- [README](../README.md) · [STATUS](../STATUS.md) · [COMPONENT.toml](../COMPONENT.toml)
- [Future Plan: Linux & BSD Parity](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki/Future-Plan-Linux-and-BSD-Parity)
- [Competitor Parity & Gap Matrix](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki/Competitor-Parity-And-Gap-Matrix)
