//! Bridge DIS Entity State PDUs into CZML packets for WebSocket consumers.

/// Parse and load TOML configuration for Graupel.
pub mod config;
/// Construct CZML packets from tracked entities.
pub mod czml;
/// Receive and parse DIS PDUs from UDP sockets.
pub mod dis_receiver;
/// Apply DIS exercise-ID admission filtering.
pub mod exercise_filter;
/// Serve health/readiness/status HTTP endpoints.
pub mod health;
/// Track entity lifecycle state between DIS updates.
pub mod registry;
/// Build and periodically publish UCI `ServiceStatus` messages over LA-CAL.
pub mod service_status;
/// Construct CZML packets from UCI messages.
pub mod uci_czml;
/// Broadcast CZML packets to WebSocket clients.
pub mod ws_server;
