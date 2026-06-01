# Design Decisions

## Decisions

- **Stateless forwarder semantics** — Graupel avoids semantic interpretation, fusion, summarization, or enrichment of source data. It performs only the protocol adaptation required for CZML/WebSocket output: stable ID namespacing, Cesium-compatible position field shape, and explicit lifecycle deletes.

- **Raw DIS ECEF pass-through** — Graupel does no DIS coordinate conversion. It passes raw ECEF `position.cartesian` and raw DIS motion/orientation fields. The visualization client is responsible for any geodetic conversion.

- **Raw UCI payload preservation** — UCI-derived CZML packets preserve the original typed UCI message under `properties.uci`. Graupel emits only minimal metadata (`source`, `message_type`, `primary_uuid`) and avoids flattening or interpreting nested UCI semantics.

- **Cesium-required UCI angular conversion** — UCI latitude/longitude values are radians, while Cesium `cartographicDegrees` requires longitude and latitude in degrees. Graupel converts UCI angular units from radians to degrees only when emitting an obvious absolute UCI geospatial position; altitude remains meters.

- **Single exercise per instance** — Each Graupel instance has one configured `exercise_id` with exact-match filtering against DIS PDU header exercise IDs. Multi-exercise environments require multiple instances. No wildcard accept-all mode.

- **Datagram-complete parsing** — All PDUs returned by `dis_rs::parse` for each UDP datagram are processed. No first-PDU-only truncation. Zero-PDU datagrams are ignored without error.

- **Monotonic stale expiry** — Entity expiration uses monotonic timestamps (`Instant`), not wall clock. Expiry is inclusive at the boundary: `last_seen + reap_timeout <= now`. Default timeout is 30 seconds, configurable via `registry.reap_timeout_secs`.

- **Out-of-order packet rejection** — Graupel rejects out-of-order or duplicate UDP packets by comparing the 32-bit DIS header timestamp using modular arithmetic. Packets older than or equal to the last recorded timestamp are dropped to prevent visualization rubber-banding.

- **Snapshot consistency on delete** — Expired entities are removed from WebSocket snapshot state even if delete-packet serialization fails. Serialization failure may skip the live broadcast but must not leave stale entries for future clients.

- **Watch channel for snapshots** — Snapshot sharing between the blocking DIS loop and async WebSocket handlers uses `tokio::sync::watch<Vec<String>>` with `send_replace`, so the latest snapshot is retained even with no clients connected and late joiners replay the current state.

- **Snapshot-first client flow** — New WebSocket clients subscribe to the live broadcast before fetching the snapshot. This ensures no live updates are missed while the snapshot is transmitted over the network, relying on CZML's idempotency by entity ID to handle any harmless duplicate updates during the overlap.

- **Disconnect detection via drain racing** — Each WebSocket client handler drains inbound frames and races that against outbound broadcast forwarding, so close/error/EOF disconnects terminate handlers promptly.

- **Force ID normalization** — `ForceId` is mapped to integers: friendly=1, opposing=2, neutral=3, other/unknown=0.

- **No `clap` dependency** — CLI uses manual argument parsing with `-h/--help` and `--config <path>` required for startup.

- **Container-first build** — Standard build uses `Containerfile` (multi-stage Rust builder + minimal runtime). Host Make targets exist for CI and must work without a container runtime.

- **Separated check and audit** — `CMD_CHECK` runs `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo doc --no-deps`. `CMD_AUDIT` runs `cargo audit` as a separate target so security advisory checks do not block the fast feedback loop.

- **Graceful WebSocket shutdown** — On SIGINT/SIGTERM, the accept loop exits, active client handlers receive best-effort WebSocket Close frames, and shutdown awaits WS task completion before process exit.

- **Rapid TCP restarts** — TCP listener endpoints (`health`, `websocket`) use `tokio::net::TcpSocket::new_v4()` to explicitly set `SO_REUSEADDR` before binding, preventing `EADDRINUSE` errors during immediate orchestrator restarts.

- **Dedicated health listener** — Graupel exposes `/health`, `/ready`, `/status`, and `/metrics` on a dedicated HTTP listener (`health.address:health.port`) so container and orchestrator probes are independent from WebSocket traffic.

- **Readiness gate on startup/shutdown** — Readiness is represented by a shared atomic flag set `true` only after startup completes and reset to `false` before shutdown, so traffic drains before process exit.

- **Scoped default log filter** — Default tracing filter is `graupel=info` to reduce dependency log noise while preserving application lifecycle logs.

- **Verification script portability** — Verification scripts detect container runtime once (`podman` fallback to `docker`) and route all lifecycle commands through that runtime.

- **Required LA-CAL connection identity** — LA-CAL settings are required configuration. `la-cal.ws_url` must parse as a `ws://` WebSocket request URL compatible with the LA-CAL client stack, and `la-cal.service_id` must satisfy the OWP identifier grammar before startup continues.

- **Namespaced CZML entity IDs** — DIS-derived CZML IDs use `dis-<site>-<application>-<entity>` and UCI-derived CZML IDs use `uci-<UUID>` so truth data and UCI-derived perceived/status data cannot collide.

- **Source-driven UCI lifecycle** — UCI-derived CZML packets do not use Graupel's DIS stale-timeout policy. UCI delete packets are emitted only from explicit source lifecycle signals such as `ObjectState::REMOVED`.

## Constraints

- DIS decoding depends on `dis-rs` 0.13.
- Transport: UDP input (multicast or unicast), WebSocket text frame output, and configured LA-CAL OWP WebSocket client endpoint.
- CLI requires `--config <path>` — no env-var or default-path config loading.

## Open Questions
