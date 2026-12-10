# Changelog

All notable changes to Hello World Starter Kit (HWSK) `viz/graupel` will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Calendar Versioning](https://calver.org/) (`vYYYY.MM.NN`).

## [v2026.11.01](https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/releases/v2026.11.01) ([diff](https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/compare/v2026.10.02...v2026.11.01))

### Added

- Periodic Universal Command and Control Interface (UCI) v2.5 `ServiceStatus` publication on `mission.service-status` with process uptime and `Normal`/`Degraded` health reporting.
- Container healthchecks in `compose.yaml` and `compose.dev.yaml`.
- Project icon asset (`docs/graupel-icon.png`).

### Changed

- Upgraded container base images to AlmaLinux 10.2.
- Upgraded Rust to `1.98.1` and Cargo workspace dependencies.
- Upgraded metrics stack images to Prometheus `v3.15.0` and Grafana `13.2.2`.
- Made `Containerfile` self-contained by fetching `sleet` internally during container builds.
- Removed sibling-repository checkout requirement from `scripts/verify-container-dis.sh`.
- Defaulted local WebSocket and health bind addresses to `127.0.0.1` and added `GRAUPEL_WS_ADDRESS` and `GRAUPEL_HEALTH_ADDRESS` environment overrides (`0.0.0.0` in `Containerfile`).

### Removed

- Legacy shell wrapper scripts (`scripts/verify-czml-shape.sh` and `scripts/verify-stale-delete.sh`) in favor of invoking `scripts/verify_czml.py` directly.

### Fixed

- Reconnected automatically when any configured Open Mission Systems (OMS) Language-Agnostic Critical Abstraction Layer (LA-CAL) topic subscription fails instead of reporting a healthy subscriber state.
- Treated empty or whitespace-only `GRAUPEL_NAMESPACE_UUID` and `GRAUPEL_MISSION_NAME` environment variables as unset.
- Ran `--health-check` synchronously without starting the async runtime.
- Logged WebSocket client connections at `INFO` only after WebSocket upgrade completes.

### Security

- Bounded WebSocket server upgrade handshake timeouts, concurrent client connections, and inbound frame sizes.

## [v2026.10.02](https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/releases/v2026.10.02) ([diff](https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/compare/v2026.10.01...v2026.10.02))

### Changed

- Pinned `infra/sleet` dependency checkouts to explicit release tags in build workflows.
- Standardized `CONTRIBUTING.md` to HWSK conventions.

### Fixed

- Bounded `EntityRegistry` capacity and reconnect snapshot retention per Distributed Interactive Simulation (DIS) and UCI domain with LRU eviction, excluding transient detections and alerts from reconnect snapshots.
- Flushed WebSocket pong responses and close handshakes promptly on client disconnect and server shutdown.
- Configured explicit 4 MiB LA-CAL WebSocket frame, message, and write-buffer limits.

### Security

- Verified `rustup-init` downloads with SHA-256 checksums in `Containerfile`.
- Restricted anonymous Grafana access in `compose.metrics.yaml` to `Viewer`.

## [v2026.10.01](https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/releases/v2026.10.01) ([diff](https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/compare/v2026.09.01...v2026.10.01))

### Added

- Consolidated Python Cesium Language (CZML) shape and stale-delete verification tool (`scripts/verify_czml.py`).
- Third-party license report (`THIRD_PARTY_LICENSES.html`) generation and bundling in release archives.

### Changed

- Adopted the unified HWSK `Makefile` workflow, locked Cargo builds, and shared CI pipeline configuration.
- Upgraded metrics stack images to Prometheus `v3.13.4` and Grafana `13.0.11`.

## [v2026.09.01](https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/releases/v2026.09.01) ([diff](https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/compare/v2026.06.01...v2026.09.01))

### Added

- Multi-architecture (`linux/amd64` and `linux/arm64`) container builds and CycloneDX Software Bill of Materials (SBOM) generation.
- Standalone native `graupel` binaries and per-architecture runtime and developer kit release archives.

### Changed

- Updated transitive Rust dependencies.

## [v2026.06.01](https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/releases/v2026.06.01)

### Added

- Initial release.

---

## Releases

- **[v2026.11.01](https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/releases/v2026.11.01)** ([diff](https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/compare/v2026.10.02...v2026.11.01))
- **[v2026.10.02](https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/releases/v2026.10.02)** ([diff](https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/compare/v2026.10.01...v2026.10.02))
- **[v2026.10.01](https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/releases/v2026.10.01)** ([diff](https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/compare/v2026.09.01...v2026.10.01))
- **[v2026.09.01](https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/releases/v2026.09.01)** ([diff](https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/compare/v2026.06.01...v2026.09.01))
- **[v2026.06.01](https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/releases/v2026.06.01)**

[v2026.11.01]: https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/compare/v2026.10.02...v2026.11.01
[v2026.10.02]: https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/compare/v2026.10.01...v2026.10.02
[v2026.10.01]: https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/compare/v2026.09.01...v2026.10.01
[v2026.09.01]: https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/compare/v2026.06.01...v2026.09.01
[v2026.06.01]: https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/releases/v2026.06.01
