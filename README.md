# Graupel

[![Latest Release](https://img.shields.io/gitlab/v/release/open-arsenal/ams-gra/hello-world-sk/viz/graupel)](https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/releases)
[![Pipeline Status](https://img.shields.io/gitlab/pipeline-status/open-arsenal/ams-gra/hello-world-sk/viz/graupel?branch=main)](https://gitlab.com/open-arsenal/ams-gra/hello-world-sk/viz/graupel/-/pipelines)
[![License: Apache-2.0](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](https://opensource.org/licenses/Apache-2.0)

> Graupel is a simulation-to-CZML bridge service. It ingests DIS `EntityState` PDUs over UDP, as well as UCI messages via an OMS Language Agnostic CAL (LA-CAL), and emits CZML JSON packets over WebSocket for real-time visualization clients such as Cesium.

## Table of Contents
- [Features](#features)
- [Prerequisites](#prerequisites)
- [Installation](#installation)
- [Configuration](#configuration)
- [Basic Usage](#basic-usage)
- [Architecture](#architecture)
- [Troubleshooting](#troubleshooting)
- [License](#license)

## Features

- Receives DIS `EntityState` PDUs from UDP input
- Filters DIS PDUs by configured exercise ID
- Ingests UCI v2.5 messages via OMS LA-CAL WebSocket connection
- Maintains live entity state with configurable stale expiry
- Emits CZML arrays over WebSocket text frames
- Replays current snapshot to newly connected clients
- Sends delete packets when entities expire or receive `REMOVED` object state signals
- Design rationale and trade-offs: [docs/decisions.md](docs/decisions.md)

## Prerequisites

- Rust Toolchain (matching `rust-toolchain.toml`)
- Podman (for containerized execution)
- Sleet dependencies (requires checking out the `sleet` repository in `sleet/` or providing an override via `Cargo.toml`)

## Installation

### From Source

Build the application natively using cargo:

```bash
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

## Architecture

```mermaid
flowchart TD
    DIS[DIS Sender] -- "UDP :21100" --> G[Graupel]
    OMS[OMS LA-CAL] -- "WebSocket (LA-CAL)" --> G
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

