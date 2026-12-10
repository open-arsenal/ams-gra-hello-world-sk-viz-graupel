# Graupel

[![Latest Release](https://img.shields.io/gitlab/v/release/open-arsenal/ams-gra/hello-world-sk/viz/graupel)](https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/releases)
[![Pipeline Status](https://img.shields.io/gitlab/pipeline-status/open-arsenal/ams-gra/hello-world-sk/viz/graupel?branch=main)](https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/pipelines)
[![License: Apache-2.0](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](https://opensource.org/licenses/Apache-2.0)

> Graupel is a simulation-to-CZML bridge service. It ingests DIS `EntityState` PDUs over UDP and UCI v2.5 messages via an OMS Language Agnostic CAL (LA-CAL), periodically publishes UCI v2.5 `ServiceStatus` messages onto LA-CAL topic `mission.service-status`, and emits CZML JSON packets over WebSocket for real-time visualization clients such as Cesium.

## Table of Contents
- [Features](#features)
- [Prerequisites](#prerequisites)
- [Installation](#installation)
- [Configuration](#configuration)
- [Basic Usage](#basic-usage)
- [Supported Development Paths](#supported-development-paths)
- [Architecture](#architecture)
- [Troubleshooting](#troubleshooting)
- [License](#license)

## Features

- Receives DIS `EntityState` PDUs from UDP input
- Filters DIS PDUs by configured exercise ID
- Ingests UCI v2.5 messages via OMS LA-CAL WebSocket connection
- Publishes periodic UCI v2.5 `ServiceStatus` messages onto LA-CAL topic `mission.service-status` (`Normal` / `Degraded` with deterministic `UUIDv5` `ServiceID`)
- Maintains live entity state with configurable stale expiry
- Emits CZML arrays over WebSocket text frames
- Replays current snapshot to newly connected clients
- Sends delete packets when entities expire or receive `REMOVED` object state signals
- Design rationale and trade-offs: [docs/decisions.md](docs/decisions.md)

## Prerequisites

- Local Rust Toolchain matching `rust-toolchain.toml` (for host builds)
- Podman (for containerized builds and execution)
- GNU Make (for driving build and test targets)

## Installation

### From Source

Stage the local `sleet/` path dependencies first (or use `make build` for a debug build), then build natively using cargo:

```bash
make ensure-sleet
cargo build --release
```

### Container Build

Build the container image manually:

```bash
podman build -f Containerfile -t localhost/graupel:latest .
```

## Basic Usage

### Container

Run the published image:

```bash
podman-compose up -d
```

Run with local source build via Make:

```bash
make compose-build-up
```

Run manual container override (requires `--network host` for multicast reception):

```bash
podman run --network host \
  -v "$PWD/config:/config:ro" \
  localhost/graupel:latest \
  --config /config/graupel.toml
```

### Native Execution

Run the application natively using cargo:

```bash
cargo run -- --config config/graupel.toml
```

## Supported Development Paths

This repository adopts the Unified Makefile Contract (`CONTAINER ?= 0`) and supports four development workflows:

### 1. Direct Host Execution (Default)
Run validation and builds directly on the host using the local Rust toolchain:
```bash
make check       # Format, Clippy, and documentation checks
make test        # Run workspace test suite (unit and integration tests)
make gate-fast   # Fast iteration loop (check-fast + test-fast)
make gate        # Full validation gate (check + test + audit)
make build       # Compile workspace in debug profile
```
*Note: Container builds fetch `SLEET_REPO` at `SLEET_REF` directly inside `Containerfile`; native host targets copy from `/build/sleet` or clone `SLEET_REPO` at `SLEET_VERSION` via `make ensure-sleet`.*

### 2. Containerized Development (`CONTAINER=1`)
Wrap execution in a development container via Podman without installing local Rust tooling:
```bash
export CONTAINER=1
make gate-fast   # Executes check-fast and test-fast inside graupel-dev container
make gate        # Executes full validation gate inside container
```

### 3. Container Image Assembly
Build the multi-stage container images locally:
```bash
make build-runtime-image    # Build minimal production runtime image (graupel:latest)
make build-builder-image    # Build builder/dev images (graupel-builder:latest, graupel-dev:latest)
make image                  # Alias to build-runtime-image
make verify-czml-shape      # Verify live CZML output (python3 scripts/verify_czml.py)
make verify-stale-delete    # Verify live CZML + stale delete (python3 scripts/verify_czml.py --stale-delete)
```

### 4. Devcontainer Integration
Open in VS Code Dev Containers or any OCI-compliant devcontainer CLI (`.devcontainer/devcontainer.json` targets the `dev` stage in `Containerfile`).

## Architecture

```mermaid
flowchart TD
    DIS[DIS Sender] -- "UDP :21100" --> G[Graupel]
    OMS[OMS LA-CAL] -- "UCI subscriptions (LA-CAL)" --> G
    G -- "UCI ServiceStatus (mission.service-status)" --> OMS
    G -- "WebSocket (TCP) :21400" --> WS[WebSocket Clients]
```

See [docs/architecture.md](docs/architecture.md) for component and data-flow details, and [docs/contracts.md](docs/contracts.md) for transport/interface contracts.

## Configuration

Graupel is configured with a TOML file passed via `--config <path>`.

```toml
[dis]
multicast_addr = "239.1.2.3"
port = 21100
exercise_id = 1
# multicast_iface = "0.0.0.0" # optional

[websocket]
address = "0.0.0.0"
port = 21400

[la-cal]
ws_url = "ws://127.0.0.1:21402"
service_id = "graupel"
subscriptions = [
    { sid = "s4", message_name = "SystemStatus", topic = "mission.system-status" }
]
service_status_interval_secs = 5

[health]
enabled = true
address = "0.0.0.0"
port = 21401

[registry]
reap_timeout_secs = 30
```

Health endpoints:
- `GET /health` (liveness)
- `GET /ready` (readiness)
- `GET /status` (basic runtime status)
- `GET /metrics` (Prometheus metrics)

See [docs/configuration.md](docs/configuration.md) for full configuration details.

## Troubleshooting

If you encounter issues such as missing DIS traffic, client disconnections, or build failures, please consult the [Troubleshooting Guide](docs/troubleshooting.md).

## License

Graupel is licensed under Apache 2.0. See `LICENSE` and `INTENT.md` for detailed licensing guidelines and terms.

