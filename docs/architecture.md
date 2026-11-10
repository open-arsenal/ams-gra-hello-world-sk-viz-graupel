# Architecture

## Overview

Graupel is a CZML protocol bridge for simulation data. It ingests DIS Entity State PDUs over UDP and emits CZML JSON packets over WebSocket for visualization in Cesium-based clients. It also validates LA-CAL client connection settings and provides a thin UCI-to-CZML adapter for UCI v2.5 messages received via an OMS Language Agnostic CAL (LA-CAL). DIS positions are forwarded as raw ECEF coordinates; UCI absolute geospatial positions are emitted with Cesium-compatible `cartographicDegrees` after converting UCI latitude/longitude radians to degrees.

## Components

- **`main.rs`** — Entry point. Runs a blocking receive loop that processes incoming datagrams, sweeps stale entities, manages snapshot state, and handles SIGINT/SIGTERM for graceful shutdown.

- **`config.rs`** — Parses TOML configuration into `GraupelConfig`, including DIS input, WebSocket output, health, registry, and LA-CAL client settings. CLI requires `--config <path>` with no env-var or default-path loading.

- **`dis_receiver.rs`** — Sets up the UDP socket with multicast or unicast detection. Uses a 65,535-byte receive buffer for datagram-safe reception. Parses all PDUs from each datagram via `dis_rs::parse`.

- **`registry.rs`** — `EntityRegistry` tracks entities by DIS triplet key `(site_id, application_id, entity_id)`. Uses monotonic timestamps (`Instant`) for staleness tracking. Entities expire when `last_seen + reap_timeout <= now`.

- **`czml.rs`** — Assembles CZML packets (add/update/delete) from DIS entity data. Outputs `dis-`-prefixed entity IDs, raw ECEF coordinates in `position.cartesian`, and raw DIS kinematic fields in `properties`.

- **`uci_czml.rs`** — Thin adapter that assembles CZML packets from UCI v2.5 message structs. Outputs `uci-`-prefixed UUID IDs, preserves the raw typed UCI payload under `properties.uci`, emits only minimal metadata, and adds `position.cartographicDegrees` only for obvious absolute UCI geospatial positions.

- **`ws_server.rs`** — WebSocket fan-out server. Live updates broadcast via `tokio::broadcast`. Late-joiner snapshot replay via `tokio::sync::watch<Vec<String>>` with `send_replace` semantics. Each client handler drains inbound frames and races against outbound forwarding so disconnects are detected promptly.

- **`health.rs`** — Operational HTTP probe endpoints (`/health`, `/ready`, `/status`, `/metrics`). Readiness is controlled by a shared atomic flag that flips to ready after startup and flips to not-ready during shutdown.

## Data Flow

```
UDP datagrams
  → dis_receiver (parse all PDUs per datagram)
  → exercise ID filter (exact match, non-matching dropped)
  → EntityRegistry (add/update with monotonic timestamp)
  → czml (assemble CZML JSON packet)
  → broadcast channel (fan-out to connected WebSocket clients)

OMS LA-CAL WebSocket (UCI messages)
  → mission ID filter (exact match, non-matching dropped)
  → uci_czml adapter (assemble CZML JSON packet)
  → broadcast channel + stateful snapshot update (keyed by uci-<message_type>-<UUID>; transient detections/alerts are live-only)

Stale sweep (once per receive-loop iteration):
  → EntityRegistry (find expired entities)
  → czml (assemble delete packets)
  → broadcast channel + snapshot update

WebSocket client connect:
  → subscribe to live broadcast
  → replay current snapshot (one packet per entity)

Health probe requests:
  → /health (always 200 when process is alive)
  → /ready (200 when startup complete, 503 during startup/shutdown)
  → /status (JSON with version + uptime)
  → /metrics (Prometheus telemetry)
```
