//! Run the Graupel DIS-to-CZML bridge process.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::Context;
use dis_rs::model::PduBody;
use sleet_types::uci::v2_5::{
    MeasurementKinematicsChoiceType, ObservationMeasurementReportMt, ServiceIdType, UciMessage,
};
use tokio::sync::watch;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use graupel::config::GraupelConfig;
use graupel::czml::{
    entity_add_packet, entity_delete_packet, entity_update_packet, format_entity_id,
};
use graupel::dis_receiver::DisReceiver;
use graupel::exercise_filter::{configured_exercise_id_u8, exercise_matches};
use graupel::health::{HealthState, router as health_router};
use graupel::registry::{EntityRegistry, RegistryEvent};
use graupel::service_status::{
    ServiceStatusIdentity, ServiceStatusPublisherConfig, run_service_status_publisher,
};
use graupel::ws_server::WsServer;
use uuid::Uuid;

fn get_uci_message_service_id(message: &UciMessage) -> Option<&ServiceIdType> {
    match message {
        UciMessage::ServiceStatus(m) => Some(&m.message_data.service_id),
        UciMessage::PositionReport(m) => m.message_header.service_id.as_ref(),
        UciMessage::PositionReportDetailed(m) => m.message_header.service_id.as_ref(),
        UciMessage::NavigationReport(m) => m.message_header.service_id.as_ref(),
        UciMessage::SystemStatus(m) => m.message_header.service_id.as_ref(),
        UciMessage::SubsystemStatus(m) => m.message_header.service_id.as_ref(),
        UciMessage::OperatorNotification(m) => m.message_header.service_id.as_ref(),
        UciMessage::EsmActivity(m) => m.message_header.service_id.as_ref(),
        UciMessage::SignalReport(m) => m.message_header.service_id.as_ref(),
        UciMessage::PoActivity(m) => m.message_header.service_id.as_ref(),
        UciMessage::ObservationMeasurementReport(m) => m.message_header.service_id.as_ref(),
        UciMessage::RoutePlan(m) => m.message_header.service_id.as_ref(),
        UciMessage::RouteActivityPlan(m) => m.message_header.service_id.as_ref(),
        UciMessage::RoutePlanExecutionStatus(m) => m.message_header.service_id.as_ref(),
    }
}

fn format_uci_service_id(service_id: Option<&ServiceIdType>) -> Cow<'_, str> {
    service_id.map_or(Cow::Borrowed("unknown"), |id| {
        match id.descriptive_label.as_deref() {
            Some(label) if !label.is_empty() => Cow::Owned(format!("{} ({})", label, id.uuid)),
            _ => Cow::Borrowed(id.uuid.as_str()),
        }
    })
}

fn observation_measurement_report_has_los_az_el(message: &ObservationMeasurementReportMt) -> bool {
    message
        .message_data
        .observation_measurement
        .iter()
        .flat_map(|observation| observation.measurements.iter())
        .any(|measurement| {
            matches!(
                measurement.measurement_kinematics.as_ref(),
                Some(MeasurementKinematicsChoiceType::LosAzEl { .. })
            )
        })
}

fn process_uci_payload(
    sid: &str,
    payload: &str,
    message_name: &str,
    active_mission_uuid: Option<Uuid>,
) -> Option<serde_json::Result<serde_json::Value>> {
    let parsed: Result<UciMessage, _> = serde_json::from_str(payload);
    match parsed {
        Ok(message) => {
            let uci_service_id = format_uci_service_id(get_uci_message_service_id(&message));

            // Try MissionID filtering natively
            if let Some(mission_uuid) = active_mission_uuid {
                let message_mission_uuid = match &message {
                    UciMessage::PositionReport(m) => m.message_header.mission_id.as_ref(),
                    UciMessage::PositionReportDetailed(m) => m.message_header.mission_id.as_ref(),
                    UciMessage::NavigationReport(m) => m.message_header.mission_id.as_ref(),
                    UciMessage::SystemStatus(m) => m.message_header.mission_id.as_ref(),
                    UciMessage::ServiceStatus(m) => m.message_header.mission_id.as_ref(),
                    UciMessage::SubsystemStatus(m) => m.message_header.mission_id.as_ref(),
                    UciMessage::OperatorNotification(m) => m.message_header.mission_id.as_ref(),
                    UciMessage::EsmActivity(m) => m.message_header.mission_id.as_ref(),
                    UciMessage::SignalReport(m) => m.message_header.mission_id.as_ref(),
                    UciMessage::PoActivity(m) => m.message_header.mission_id.as_ref(),
                    UciMessage::ObservationMeasurementReport(m) => {
                        m.message_header.mission_id.as_ref()
                    }
                    UciMessage::RoutePlan(m) => m.message_header.mission_id.as_ref(),
                    UciMessage::RouteActivityPlan(m) => m.message_header.mission_id.as_ref(),
                    UciMessage::RoutePlanExecutionStatus(m) => m.message_header.mission_id.as_ref(),
                }
                .and_then(|id| Uuid::parse_str(&id.uuid).ok());

                if message_mission_uuid != Some(mission_uuid) {
                    tracing::debug!(
                        sid = %sid,
                        uci_service_id = %uci_service_id.as_ref(),
                        expected_mission = %mission_uuid,
                        message_mission = ?message_mission_uuid,
                        "[UCI] DROP {} mismatched MissionID", message_name
                    );
                    return None;
                }
            }

            tracing::debug!(
                sid = %sid,
                uci_service_id = %uci_service_id.as_ref(),
                "[UCI] RECV {}", message_name
            );

            let mut translated = None;
            match &message {
                UciMessage::PositionReport(m) => {
                    translated = Some(graupel::uci_czml::translate_position_report(m));
                }
                UciMessage::PositionReportDetailed(m) => {
                    translated = Some(graupel::uci_czml::translate_position_report_detailed(m));
                }
                UciMessage::NavigationReport(m) => {
                    translated = Some(graupel::uci_czml::translate_navigation_report(m));
                }
                UciMessage::SystemStatus(m) => {
                    translated = Some(graupel::uci_czml::translate_system_status(m));
                }
                UciMessage::ServiceStatus(m) => {
                    translated = Some(graupel::uci_czml::translate_service_status(m));
                }
                UciMessage::SubsystemStatus(m) => {
                    translated = Some(graupel::uci_czml::translate_subsystem_status(m));
                }
                UciMessage::OperatorNotification(m) => {
                    translated = Some(graupel::uci_czml::translate_operator_notification(m));
                }
                UciMessage::EsmActivity(m) => {
                    translated = Some(graupel::uci_czml::translate_esm_activity(m));
                }
                UciMessage::SignalReport(m) => {
                    translated = Some(graupel::uci_czml::translate_signal_report(m));
                }
                UciMessage::PoActivity(m) => {
                    translated = Some(graupel::uci_czml::translate_po_activity(m));
                }
                UciMessage::ObservationMeasurementReport(m) => {
                    if !observation_measurement_report_has_los_az_el(m) {
                        tracing::warn!(
                            sid = %sid,
                            uci_service_id = %uci_service_id.as_ref(),
                            observation_measurement_report_id = %m.message_data.observation_measurement_report_id.uuid,
                            "[UCI] DROP ObservationMeasurementReport invalid data: missing LOS_AzEl measurement kinematics"
                        );
                        return None;
                    }

                    let packet = graupel::uci_czml::translate_observation_measurement_report(m);
                    if let Err(e) = &packet {
                        tracing::warn!(
                            error = %e,
                            sid = %sid,
                            uci_service_id = %uci_service_id.as_ref(),
                            observation_measurement_report_id = %m.message_data.observation_measurement_report_id.uuid,
                            "[UCI] DROP ObservationMeasurementReport invalid data: translation failed"
                        );
                        return None;
                    }
                    translated = Some(packet);
                }
                // Handle unmapped payloads that parse but don't translate
                _ => {
                    tracing::debug!(
                        sid = %sid,
                        uci_service_id = %uci_service_id.as_ref(),
                        "UCI message not translated (unsupported type)"
                    );
                }
            }

            translated
        }
        Err(e) => {
            tracing::warn!(
                sid = %sid,
                "failed to parse UCI message, dropping payload"
            );
            tracing::debug!(
                error = %e,
                sid = %sid,
                "UCI message parse error details"
            );
            None
        }
    }
}

fn describe_metrics() {
    metrics::describe_gauge!(
        "graupel_entities_tracked_active",
        "Current number of DIS entities tracked in the registry."
    );
    metrics::describe_counter!(
        "graupel_pdu_received_total",
        "Total number of DIS EntityState PDUs received and processed."
    );
    metrics::describe_counter!(
        "graupel_pdu_dropped_total",
        "Total number of DIS PDUs dropped (e.g. exercise ID mismatch or non-EntityState)."
    );
    metrics::describe_counter!(
        "graupel_uci_messages_received_total",
        "Total number of UCI messages received via LA-CAL."
    );
    metrics::describe_counter!(
        "graupel_uci_messages_translated_total",
        "Total number of UCI messages successfully translated to CZML."
    );
    metrics::describe_counter!(
        "graupel_czml_broadcast_total",
        "Total number of CZML packets broadcast to WebSocket clients."
    );

    // Pre-initialize metrics so they appear in Prometheus as 0 before any events occur
    metrics::gauge!("graupel_entities_tracked_active").set(0.0);
    metrics::counter!("graupel_pdu_received_total").absolute(0);
    metrics::counter!("graupel_uci_messages_received_total").absolute(0);
    metrics::counter!("graupel_uci_messages_translated_total").absolute(0);
    metrics::counter!("graupel_czml_broadcast_total").absolute(0);

    // Pre-initialize labeled metrics
    for reason in &["exercise_id_mismatch", "non_entity_state"] {
        metrics::counter!("graupel_pdu_dropped_total", "reason" => *reason).absolute(0);
    }
}

/// Build the multi-thread Tokio runtime for the bridge service.
fn service_runtime() -> anyhow::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("starting service runtime")
}

fn main() -> anyhow::Result<()> {
    let cli_action = match parse_cli_args() {
        Ok(action) => action,
        Err(e) => {
            eprintln!("{e}\n{}", usage_text());
            std::process::exit(1);
        }
    };

    match cli_action {
        CliAction::Help => {
            println!("{}", usage_text());
            Ok(())
        }
        CliAction::HealthCheck(port) => match graupel::health::run_health_check(port) {
            Ok(()) => Ok(()),
            Err(e) => {
                eprintln!("health check failed: {e}");
                std::process::exit(1);
            }
        },
        CliAction::Run(config_path) => service_runtime()?.block_on(async {
            // Bootstrap a temporary text subscriber until log_format is loaded from config.
            let env_filter = EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("graupel=info"));
            let bootstrap_guard = tracing::subscriber::set_default(
                tracing_subscriber::registry()
                    .with(env_filter)
                    .with(tracing_subscriber::fmt::layer().with_target(true)),
            );
            let config = GraupelConfig::from_file(&config_path)
                .with_context(|| format!("loading config from {}", config_path.display()))?;

            let final_filter = EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("graupel=info"));

            // Drop the bootstrap guard so our newly initialized global subscriber takes effect on the main thread
            drop(bootstrap_guard);

            let metrics_handle = metrics_exporter_prometheus::PrometheusBuilder::new()
                .install_recorder()
                .map_err(|e| anyhow::anyhow!("metrics recorder initialization error: {e}"))?;
            describe_metrics();

            if config.log_format == "json" {
                tracing_subscriber::registry()
                    .with(final_filter)
                    .with(
                        tracing_subscriber::fmt::layer()
                            .json()
                            .with_target(true)
                            .with_current_span(true),
                    )
                    .init();
            } else {
                tracing_subscriber::registry()
                    .with(final_filter)
                    .with(tracing_subscriber::fmt::layer().with_target(true))
                    .init();
            }

            let resolved_ws_address = config
                .websocket
                .resolve_address(std::env::var("GRAUPEL_WS_ADDRESS").ok())
                .context("resolving WebSocket listener address")?;
            let resolved_health_address = config
                .health
                .resolve_address(std::env::var("GRAUPEL_HEALTH_ADDRESS").ok())
                .context("resolving health listener address")?;

            tracing::info!(
                log_format = %config.log_format,
                multicast_addr = %config.dis.multicast_addr,
                port = config.dis.port,
                exercise_id = config.dis.exercise_id,
                ws_address = %resolved_ws_address,
                ws_port = config.websocket.port,
                reap_timeout_secs = config.registry.reap_timeout_secs,
                health_enabled = config.health.enabled,
                health_address = %resolved_health_address,
                health_port = config.health.port,
                "config loaded"
            );

            let configured_exercise_id = configured_exercise_id_u8(config.dis.exercise_id)
                .context("converting configured exercise ID to DIS header width")?;

            let started_at = Instant::now();

            // Resolve UUIDv5 configuration logic
            let env_namespace = std::env::var("GRAUPEL_NAMESPACE_UUID")
                .ok()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty());
            let env_mission = std::env::var("GRAUPEL_MISSION_NAME")
                .ok()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty());
            let mission_name = env_mission
                .clone()
                .or_else(|| config.identity.mission_name.clone());

            let (namespace_uuid, system_uuid, subsystem_uuid, mission_uuid) =
                config.identity.resolve_uuids(env_namespace, env_mission)?;

            tracing::info!(
                system_id = %system_uuid,
                subsystem_id = %subsystem_uuid,
                mission_id_filter = ?mission_uuid,
                "resolved component identity UUIDs"
            );

            let reap_timeout = Duration::from_secs(config.registry.reap_timeout_secs);

            let running = Arc::new(AtomicBool::new(true));
            let ready = Arc::new(AtomicBool::new(false));
            let uci_subscriber_healthy = Arc::new(AtomicBool::new(false));

            let (health_shutdown_tx, health_handle) = if config.health.enabled {
                let health_port = config
                    .health
                    .resolve_port(std::env::var("GRAUPEL_HEALTH_PORT").ok())
                    .context("resolving health listener port")?;
                let health_addr = format!("{resolved_health_address}:{health_port}");
                let health_socket_addr = tokio::net::lookup_host(&health_addr)
                    .await
                    .with_context(|| format!("resolving health listener address {health_addr}"))?
                    .find(std::net::SocketAddr::is_ipv4)
                    .with_context(|| format!("no IPv4 addresses found for {health_addr}"))?;
                let socket = tokio::net::TcpSocket::new_v4()
                    .context("creating IPv4 socket for health listener")?;
                socket
                    .set_reuseaddr(true)
                    .context("setting SO_REUSEADDR on health socket")?;
                socket
                    .bind(health_socket_addr)
                    .with_context(|| format!("binding health socket to {health_socket_addr}"))?;
                let listener = socket.listen(1024).context("listening on health socket")?;

                let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
                let state = HealthState::new(Arc::clone(&ready), Some(metrics_handle));
                let app = health_router(state);

                tracing::info!(addr = %health_addr, "health server listening");
                let handle = tokio::spawn(async move {
                    let server = axum::serve(listener, app).with_graceful_shutdown(async move {
                        let _ = shutdown_rx.changed().await;
                    });

                    if let Err(e) = server.await {
                        tracing::warn!(error = %e, "health server stopped with error");
                    }
                });
                (Some(shutdown_tx), Some(handle))
            } else {
                (None, None)
            };

            let ws_server = WsServer::new(config.websocket.channel_capacity);
            let broadcast_tx = ws_server.broadcast_tx();
            let snapshot_tx = ws_server.snapshot_tx();
            let ws_shutdown = ws_server.shutdown_handle();

            let ws_addr = format!("{resolved_ws_address}:{}", config.websocket.port);
            let ws_socket_addr = tokio::net::lookup_host(&ws_addr)
                .await
                .with_context(|| format!("resolving WebSocket listener address {ws_addr}"))?
                .find(std::net::SocketAddr::is_ipv4)
                .with_context(|| format!("no IPv4 addresses found for {ws_addr}"))?;
            let socket = tokio::net::TcpSocket::new_v4()
                .context("creating IPv4 socket for WebSocket listener")?;
            socket
                .set_reuseaddr(true)
                .context("setting SO_REUSEADDR on WebSocket socket")?;
            socket
                .bind(ws_socket_addr)
                .with_context(|| format!("binding WebSocket socket to {ws_socket_addr}"))?;
            let listener = socket
                .listen(1024)
                .context("listening on WebSocket socket")?;
            tracing::info!("ws server listening addr={ws_addr}");

            let ws_handle = tokio::spawn(ws_server.run(listener));

            let (dis_tx, mut dis_rx) = tokio::sync::mpsc::channel::<(String, Option<String>)>(1024);

            let uci_broadcast_tx = broadcast_tx.clone();
            let la_cal_ws_url = config.la_cal.ws_url.clone();
            let la_cal_service_id = config.la_cal.service_id.clone();
            let la_cal_subscriptions = config.la_cal.subscriptions.clone();
            let running_uci = Arc::clone(&running);
            let subscriber_healthy_uci = Arc::clone(&uci_subscriber_healthy);
            let shared_snapshot = Arc::new(std::sync::Mutex::new(SnapshotStore::new()));
            let uci_shared_snapshot = Arc::clone(&shared_snapshot);
            let active_mission_uuid = mission_uuid;

            let dis_update_shared_snapshot = Arc::clone(&shared_snapshot);
            let dis_update_running = Arc::clone(&running);
            let dis_update_handle = tokio::spawn(async move {
                while dis_update_running.load(Ordering::Relaxed) {
                    match tokio::time::timeout(Duration::from_millis(500), dis_rx.recv()).await {
                        Ok(Some((id, Some(json_str)))) => {
                            dis_update_shared_snapshot
                                .lock()
                                .unwrap()
                                .upsert_dis(id, json_str);
                        }
                        Ok(Some((id, None))) => {
                            dis_update_shared_snapshot.lock().unwrap().remove_dis(&id);
                        }
                        Ok(None) => break,
                        Err(_) => {} // Timeout, loop back to check running flag
                    }
                }
                tracing::info!("DIS state background update loop exited");
            });

            let snapshot_loop_tx = snapshot_tx.clone();
            let snapshot_loop_map = Arc::clone(&shared_snapshot);
            let snapshot_loop_running = Arc::clone(&running);
            let snapshot_handle = tokio::spawn(async move {
                run_snapshot_loop(
                    snapshot_loop_running,
                    Duration::from_secs(1),
                    snapshot_loop_tx,
                    snapshot_loop_map,
                )
                .await;
            });

            let uci_handle = tokio::spawn(async move {
                while running_uci.load(Ordering::Relaxed) {
                    tracing::info!(ws_url = %la_cal_ws_url, "connecting to LA-CAL");

                    let options = sleet_client::InitOptions {
                        verbose: false,
                        max_message_size: MAX_LA_CAL_FRAME_BYTES,
                        max_frame_size: MAX_LA_CAL_FRAME_BYTES,
                        max_write_buffer_size: MAX_LA_CAL_FRAME_BYTES,
                        ..Default::default()
                    };
                    let mut client = match sleet_client::CalClient::connect_with_options(
                        &la_cal_ws_url,
                        &la_cal_service_id,
                        options,
                    )
                    .await
                    {
                        Ok(c) => c,
                        Err(e) => {
                            subscriber_healthy_uci.store(false, Ordering::Relaxed);
                            tracing::error!(error = %e, "failed to connect to LA-CAL");
                            tokio::time::sleep(Duration::from_secs(5)).await;
                            continue;
                        }
                    };

                    let mut all_subscribed = true;
                    for sub in &la_cal_subscriptions {
                        if let Err(e) = client
                            .subscribe(&sub.sid, &sub.message_name, &sub.topic, None)
                            .await
                        {
                            all_subscribed = false;
                            tracing::error!(error = %e, message_name = %sub.message_name, "failed to subscribe");
                        }
                    }
                    if !all_subscribed {
                        tracing::warn!(
                            ws_url = %la_cal_ws_url,
                            "incomplete LA-CAL subscriptions; reconnecting"
                        );
                        subscriber_healthy_uci.store(false, Ordering::Relaxed);
                        tokio::time::sleep(Duration::from_secs(5)).await;
                        continue;
                    }
                    subscriber_healthy_uci.store(true, Ordering::Relaxed);

                    while running_uci.load(Ordering::Relaxed) {
                        match tokio::time::timeout(Duration::from_secs(1), client.recv()).await {
                            Ok(Ok(msg)) => {
                                metrics::counter!("graupel_uci_messages_received_total")
                                    .increment(1);
                                let json_payload = msg.payload;
                                let message_name = la_cal_subscriptions
                                    .iter()
                                    .find(|sub| sub.sid == msg.sid)
                                    .map_or("Unknown", |sub| sub.message_name.as_str());
                                let translated = process_uci_payload(
                                    &msg.sid,
                                    &json_payload,
                                    message_name,
                                    active_mission_uuid,
                                );

                                if let Some(Ok(packet)) = translated {
                                    metrics::counter!("graupel_uci_messages_translated_total")
                                        .increment(1);
                                    if let Ok(json_str) = serde_json::to_string(&packet) {
                                        metrics::counter!("graupel_czml_broadcast_total")
                                            .increment(1);
                                        if let Err(e) = uci_broadcast_tx.send(json_str.clone()) {
                                            tracing::debug!(error = %e, "dropping UCI packet: broadcast channel full or closed");
                                        }
                                        let snapshot_type = canonical_uci_type_from_payload(
                                            &json_payload,
                                            message_name,
                                        );
                                        apply_uci_packet_to_snapshot(
                                            &mut uci_shared_snapshot.lock().unwrap(),
                                            snapshot_type,
                                            &packet,
                                            json_str,
                                        );
                                    }
                                } else if let Some(Err(e)) = translated {
                                    tracing::warn!(error = %e, sid = %msg.sid, "failed to translate UCI message");
                                }
                            }
                            Ok(Err(e)) => {
                                subscriber_healthy_uci.store(false, Ordering::Relaxed);
                                tracing::warn!(error = %e, "LA-CAL client receive error");
                                tokio::time::sleep(Duration::from_secs(5)).await;
                                break;
                            }
                            Err(_) => {
                                // Timeout, loop back to check running flag
                            }
                        }
                    }
                    subscriber_healthy_uci.store(false, Ordering::Relaxed);
                }
                subscriber_healthy_uci.store(false, Ordering::Relaxed);
                tracing::info!("LA-CAL receive loop exited");
            });

            let mut receiver = DisReceiver::new(&config.dis)?;
            receiver.set_read_timeout(Duration::from_secs(1))?;

            let running_recv = Arc::clone(&running);
            let recv_handle = tokio::task::spawn_blocking(move || {
                let mut registry = EntityRegistry::new();

                while running_recv.load(Ordering::Relaxed) {
                    process_receive_result(
                        receiver.recv_pdu(),
                        configured_exercise_id,
                        &mut registry,
                        reap_timeout,
                        &broadcast_tx,
                        &dis_tx,
                    );
                }

                tracing::info!(tracked_entities = registry.len(), "DIS receive loop exited");
            });

            ready.store(true, Ordering::Relaxed);

            let (service_status_shutdown_tx, service_status_shutdown_rx) = watch::channel(false);
            let service_status_config = ServiceStatusPublisherConfig {
                ws_url: config.la_cal.ws_url.clone(),
                identity: ServiceStatusIdentity {
                    namespace_uuid,
                    system_uuid,
                    mission_uuid,
                    mission_name,
                    service_id: config.la_cal.service_id.clone(),
                },
                publish_interval: Duration::from_secs(config.la_cal.service_status_interval_secs),
                started_at,
                ready: Arc::clone(&ready),
                subscriber_healthy: Arc::clone(&uci_subscriber_healthy),
            };
            let service_status_handle = tokio::spawn(run_service_status_publisher(
                service_status_config,
                service_status_shutdown_rx,
            ));

            let shutdown_reason = {
                let mut sigterm =
                    tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                        .context("failed to register SIGTERM handler")?;
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => "SIGINT (ctrl-c)",
                    _ = sigterm.recv() => "SIGTERM",
                }
            };

            tracing::info!(signal = shutdown_reason, "shutdown signal received");
            ready.store(false, Ordering::Relaxed);
            let _ = service_status_shutdown_tx.send(true);
            ws_shutdown.trigger();
            if let Some(tx) = health_shutdown_tx {
                let _ = tx.send(true);
            }
            running.store(false, Ordering::Relaxed);
            recv_handle.await.context("DIS receive task panicked")?;
            uci_handle.await.context("UCI receive task panicked")?;
            service_status_handle
                .await
                .context("ServiceStatus publisher task panicked")?;
            dis_update_handle
                .await
                .context("DIS update task panicked")?;
            snapshot_handle
                .await
                .context("Snapshot loop task panicked")?;
            ws_handle.await.context("WS server task panicked")?;
            if let Some(handle) = health_handle {
                handle.await.context("health server task panicked")?;
            }
            tracing::info!("graupel shutdown complete");
            Ok(())
        }),
    }
}

/// Process one receive-loop iteration and always run reap expiration.
fn process_receive_result(
    recv_result: anyhow::Result<Option<Vec<dis_rs::model::Pdu>>>,
    configured_exercise_id: u8,
    registry: &mut EntityRegistry,
    reap_timeout: Duration,
    broadcast_tx: &tokio::sync::broadcast::Sender<String>,
    dis_tx: &tokio::sync::mpsc::Sender<(String, Option<String>)>,
) {
    match recv_result {
        Ok(Some(pdus)) => {
            for pdu in pdus {
                if !exercise_matches(configured_exercise_id, pdu.header.exercise_id) {
                    metrics::counter!("graupel_pdu_dropped_total", "reason" => "exercise_id_mismatch").increment(1);
                    tracing::debug!(
                        configured_exercise_id,
                        received_exercise_id = pdu.header.exercise_id,
                        "[DIS] DROP {:?} mismatched ExerciseID",
                        pdu.header.pdu_type
                    );
                } else if let PduBody::EntityState(es) = &pdu.body {
                    metrics::counter!("graupel_pdu_received_total").increment(1);

                    tracing::debug!(
                        site_id = es.entity_id.simulation_address.site_id,
                        application_id = es.entity_id.simulation_address.application_id,
                        entity_id = es.entity_id.entity_id,
                        "[DIS] RECV EntityState"
                    );

                    // No conversion — pass raw PDU to registry.
                    if let Some(event) =
                        registry.update(es, pdu.header.timestamp.to_u32(), Instant::now())
                    {
                        match &event {
                            RegistryEvent::Added(key) => {
                                metrics::gauge!("graupel_entities_tracked_active").increment(1.0);
                                let et = &es.entity_type;
                                tracing::info!(
                                    entity_id = key.entity_id,
                                    site_id = key.site_id,
                                    application_id = key.application_id,
                                    entity_kind = u8::from(et.kind),
                                    entity_domain = u8::from(et.domain),
                                    marking = %es.entity_marking.marking_string,
                                    "entity added"
                                );
                                if let Some(tracked) = registry.get(key) {
                                    let packet = entity_add_packet(tracked);
                                    let id_str = format_entity_id(
                                        key.site_id,
                                        key.application_id,
                                        key.entity_id,
                                    );
                                    match serde_json::to_string(&packet) {
                                        Ok(json_str) => {
                                            metrics::counter!("graupel_czml_broadcast_total")
                                                .increment(1);
                                            let _ = broadcast_tx.send(json_str.clone());
                                            let _ = dis_tx.blocking_send((id_str, Some(json_str)));
                                        }
                                        Err(e) => {
                                            tracing::warn!(
                                                error = %e,
                                                entity_id = key.entity_id,
                                                site_id = key.site_id,
                                                application_id = key.application_id,
                                                "failed to serialize add packet; skipping broadcast"
                                            );
                                        }
                                    }
                                }
                            }
                            RegistryEvent::Updated(key) => {
                                if let Some(tracked) = registry.get(key) {
                                    let packet = entity_update_packet(tracked);
                                    let id_str = format_entity_id(
                                        key.site_id,
                                        key.application_id,
                                        key.entity_id,
                                    );
                                    match serde_json::to_string(&packet) {
                                        Ok(json_str) => {
                                            metrics::counter!("graupel_czml_broadcast_total")
                                                .increment(1);
                                            let _ = broadcast_tx.send(json_str.clone());
                                            let _ = dis_tx.blocking_send((id_str, Some(json_str)));
                                        }
                                        Err(e) => {
                                            tracing::warn!(
                                                error = %e,
                                                entity_id = key.entity_id,
                                                site_id = key.site_id,
                                                application_id = key.application_id,
                                                "failed to serialize update packet; skipping broadcast"
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                } else {
                    metrics::counter!("graupel_pdu_dropped_total", "reason" => "non_entity_state")
                        .increment(1);
                    tracing::debug!(
                        pdu_type = ?pdu.header.pdu_type,
                        "non-EntityState PDU, skipping"
                    );
                }
            }
        }
        Ok(None) => {
            tracing::debug!("recv timeout; reap sweep");
        }
        Err(e) => {
            tracing::warn!(error = %e, "recv_pdu error, continuing");
        }
    }

    sweep_reapable(registry, reap_timeout, broadcast_tx, dis_tx);
}

fn sweep_reapable(
    registry: &mut EntityRegistry,
    reap_timeout: Duration,
    broadcast_tx: &tokio::sync::broadcast::Sender<String>,
    dis_tx: &tokio::sync::mpsc::Sender<(String, Option<String>)>,
) {
    let expired = registry.expire_reapable(Instant::now(), reap_timeout);
    if expired.is_empty() {
        return;
    }

    for entity in &expired {
        metrics::gauge!("graupel_entities_tracked_active").decrement(1.0);
        tracing::info!(
            entity_id = entity.entity_id(),
            site_id = entity.site_id(),
            application_id = entity.application_id(),
            "entity expired"
        );
        let id_str = format_entity_id(
            entity.site_id(),
            entity.application_id(),
            entity.entity_id(),
        );
        let delete_pkt = entity_delete_packet(&id_str);
        let _ = dis_tx.blocking_send((id_str, None));
        match serde_json::to_string(&delete_pkt) {
            Ok(json_str) => {
                metrics::counter!("graupel_czml_broadcast_total").increment(1);
                let _ = broadcast_tx.send(json_str);
            }
            Err(e) => {
                tracing::warn!(
                    error = %e,
                    entity_id = entity.entity_id(),
                    site_id = entity.site_id(),
                    application_id = entity.application_id(),
                    "failed to serialize delete packet; skipping broadcast"
                );
            }
        }
    }
}

/// Maximum LA-CAL WebSocket message and frame size accepted by Graupel (4 `MiB`).
const MAX_LA_CAL_FRAME_BYTES: usize = 4 * 1024 * 1024;

/// Maximum number of entries retained per domain (DIS and UCI) in the reconnect snapshot store.
const MAX_SNAPSHOT_ENTRIES: usize = 1024;

/// Bounded reconnect snapshot store with isolated DIS and UCI domains, dirty tracking, and LRU eviction.
#[derive(Debug)]
struct SnapshotStore {
    dis_entries: HashMap<String, (String, u64)>,
    uci_entries: HashMap<String, (String, u64)>,
    next_seq: u64,
    max_entries_per_domain: usize,
    dirty: bool,
}

impl Default for SnapshotStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SnapshotStore {
    fn new() -> Self {
        Self::with_max_entries(MAX_SNAPSHOT_ENTRIES)
    }

    fn with_max_entries(max_entries_per_domain: usize) -> Self {
        Self {
            dis_entries: HashMap::new(),
            uci_entries: HashMap::new(),
            next_seq: 0,
            max_entries_per_domain: max_entries_per_domain.max(1),
            dirty: false,
        }
    }

    fn upsert_into_domain(
        domain: &mut HashMap<String, (String, u64)>,
        next_seq: &mut u64,
        max_entries: usize,
        dirty: &mut bool,
        key: String,
        packet_json: String,
    ) {
        *next_seq = next_seq.wrapping_add(1);
        let seq = *next_seq;

        if let Some((existing_json, existing_seq)) = domain.get_mut(&key) {
            *existing_seq = seq;
            if *existing_json != packet_json {
                *existing_json = packet_json;
                *dirty = true;
            }
            return;
        }

        while domain.len() >= max_entries {
            if let Some(oldest_key) = domain
                .iter()
                .min_by_key(|(_, (_, s))| *s)
                .map(|(k, _)| k.clone())
            {
                domain.remove(&oldest_key);
            } else {
                break;
            }
        }

        domain.insert(key, (packet_json, seq));
        *dirty = true;
    }

    fn remove_from_domain(
        domain: &mut HashMap<String, (String, u64)>,
        max_entries: usize,
        dirty: &mut bool,
        key: &str,
    ) {
        if domain.remove(key).is_some() {
            *dirty = true;
            if domain.capacity() > max_entries.saturating_mul(2) {
                domain.shrink_to(max_entries);
            }
        }
    }

    fn upsert_dis(&mut self, key: String, packet_json: String) {
        Self::upsert_into_domain(
            &mut self.dis_entries,
            &mut self.next_seq,
            self.max_entries_per_domain,
            &mut self.dirty,
            key,
            packet_json,
        );
    }

    fn remove_dis(&mut self, key: &str) {
        Self::remove_from_domain(
            &mut self.dis_entries,
            self.max_entries_per_domain,
            &mut self.dirty,
            key,
        );
    }

    fn upsert_uci(&mut self, key: String, packet_json: String) {
        Self::upsert_into_domain(
            &mut self.uci_entries,
            &mut self.next_seq,
            self.max_entries_per_domain,
            &mut self.dirty,
            key,
            packet_json,
        );
    }

    fn remove_uci(&mut self, key: &str) {
        Self::remove_from_domain(
            &mut self.uci_entries,
            self.max_entries_per_domain,
            &mut self.dirty,
            key,
        );
    }

    fn take_if_dirty(&mut self) -> Option<Vec<String>> {
        if !self.dirty {
            return None;
        }
        self.dirty = false;
        Some(
            self.dis_entries
                .values()
                .chain(self.uci_entries.values())
                .map(|(json, _)| json.clone())
                .collect(),
        )
    }
}

/// Extract the canonical UCI message type from a raw OMS JSON payload when available.
fn canonical_uci_type_from_payload<'a>(payload: &str, fallback: &'a str) -> &'a str {
    const CANDIDATES: [&str; 12] = [
        "PositionReportDetailed",
        "PositionReport",
        "NavigationReport",
        "SystemStatus",
        "SubsystemStatus",
        "ServiceStatus",
        "OperatorNotification",
        "ESM_Activity",
        "SignalReport",
        "PO_Activity",
        "ObservationMeasurementReport",
        "Entity",
    ];
    if let Ok(serde_json::Value::Object(root)) = serde_json::from_str::<serde_json::Value>(payload)
    {
        for candidate in CANDIDATES {
            if root.contains_key(candidate) {
                return candidate;
            }
        }
    }
    fallback
}

/// Apply a translated UCI CZML packet to the reconnect snapshot store.
fn apply_uci_packet_to_snapshot(
    store: &mut SnapshotStore,
    message_type: &str,
    packet: &serde_json::Value,
    json_str: String,
) {
    match graupel::uci_czml::classify_uci_snapshot_packet(message_type, packet) {
        Some(graupel::uci_czml::UciSnapshotUpdate::Upsert { key }) => {
            store.upsert_uci(key, json_str);
        }
        Some(graupel::uci_czml::UciSnapshotUpdate::Remove { key }) => {
            store.remove_uci(&key);
        }
        Some(graupel::uci_czml::UciSnapshotUpdate::LiveOnly) | None => {}
    }
}

/// Publish the latest full snapshot for future client connections when dirty.
fn update_snapshot(
    snapshot_tx: &watch::Sender<Vec<String>>,
    snapshot_store: &std::sync::Mutex<SnapshotStore>,
) {
    let maybe_packets = snapshot_store.lock().unwrap().take_if_dirty();
    if let Some(packets) = maybe_packets {
        snapshot_tx.send_replace(packets);
    }
}

/// Run a periodic background task to update the snapshot watch channel.
async fn run_snapshot_loop(
    running: Arc<AtomicBool>,
    interval_duration: Duration,
    snapshot_tx: watch::Sender<Vec<String>>,
    snapshot_store: Arc<std::sync::Mutex<SnapshotStore>>,
) {
    let mut interval = tokio::time::interval(interval_duration);
    while running.load(Ordering::Relaxed) {
        interval.tick().await;
        update_snapshot(&snapshot_tx, &snapshot_store);
    }
    tracing::info!("snapshot background loop exited");
}

fn usage_text() -> &'static str {
    "Usage: graupel --config <path> | --health-check\n\nOptions:\n  --config <path>  Path to TOML configuration file\n  --health-check   Run a fast HTTP health check locally (requires GRAUPEL_HEALTH_PORT env var)\n  -h, --help       Print this help message"
}

#[derive(Debug, PartialEq)]
enum CliAction {
    Run(PathBuf),
    HealthCheck(u16),
    Help,
}

fn parse_cli_args_from<'a, I, E>(args: I, env_var: E) -> Result<CliAction, String>
where
    I: Iterator<Item = &'a str>,
    E: Fn(&str) -> Result<String, std::env::VarError>,
{
    let mut args_iter = args.peekable();
    let _program = args_iter.next();

    let mut config_path = None;

    while let Some(arg) = args_iter.next() {
        if arg == "--help" || arg == "-h" {
            return Ok(CliAction::Help);
        } else if arg == "--health-check" {
            if let Some(&next) = args_iter.peek()
                && !next.starts_with('-')
            {
                return Err(format!("unexpected argument: {next}"));
            }
            let port =
                match env_var("GRAUPEL_HEALTH_PORT") {
                    Ok(port_str) => port_str
                        .parse::<u16>()
                        .map_err(|_| format!("invalid port in GRAUPEL_HEALTH_PORT: {port_str}"))?,
                    Err(_) => return Err(
                        "GRAUPEL_HEALTH_PORT environment variable is required for --health-check"
                            .to_string(),
                    ),
                };
            return Ok(CliAction::HealthCheck(port));
        } else if arg == "--config" {
            if let Some(path) = args_iter.next() {
                config_path = Some(PathBuf::from(path));
            } else {
                return Err("--config requires an argument".to_string());
            }
        }
    }

    config_path.map_or_else(
        || Err("Missing required argument --config <PATH>".to_string()),
        |path| Ok(CliAction::Run(path)),
    )
}

fn parse_cli_args() -> Result<CliAction, String> {
    let args: Vec<String> = std::env::args().collect();
    parse_cli_args_from(args.iter().map(std::string::String::as_str), |k| {
        std::env::var(k)
    })
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use dis_rs::entity_state::builder::EntityStateBuilder;
    use dis_rs::model::{EntityId, Location};
    use tokio::sync::{broadcast, watch};

    use super::{
        CliAction, SnapshotStore, apply_uci_packet_to_snapshot, canonical_uci_type_from_payload,
        format_entity_id, process_receive_result, process_uci_payload, run_snapshot_loop,
        update_snapshot, usage_text,
    };
    use graupel::registry::EntityRegistry;

    #[test]
    fn test_cli_action_enum() {
        assert_eq!(CliAction::HealthCheck(21401), CliAction::HealthCheck(21401));
        assert!(usage_text().contains("--health-check"));
    }

    #[test]
    fn test_parse_cli_args_from() {
        use super::parse_cli_args_from;
        use std::path::PathBuf;

        // Health check with valid env var
        assert_eq!(
            parse_cli_args_from(["graupel", "--health-check"].iter().copied(), |key| {
                if key == "GRAUPEL_HEALTH_PORT" {
                    Ok("21401".to_string())
                } else {
                    Err(std::env::VarError::NotPresent)
                }
            }),
            Ok(CliAction::HealthCheck(21401))
        );

        // Health check missing env var
        assert!(
            parse_cli_args_from(["graupel", "--health-check"].iter().copied(), |_| Err(
                std::env::VarError::NotPresent
            ))
            .is_err()
        );

        // Health check invalid env var
        assert!(
            parse_cli_args_from(["graupel", "--health-check"].iter().copied(), |key| {
                if key == "GRAUPEL_HEALTH_PORT" {
                    Ok("invalid".to_string())
                } else {
                    Err(std::env::VarError::NotPresent)
                }
            })
            .is_err()
        );

        // Health check with argument should fail
        assert!(
            parse_cli_args_from(
                ["graupel", "--health-check", "9090"].iter().copied(),
                |key| if key == "GRAUPEL_HEALTH_PORT" {
                    Ok("21401".to_string())
                } else {
                    Err(std::env::VarError::NotPresent)
                }
            )
            .is_err()
        );

        // Help
        assert_eq!(
            parse_cli_args_from(["graupel", "--help"].iter().copied(), |_| Err(
                std::env::VarError::NotPresent
            )),
            Ok(CliAction::Help)
        );

        // Run mode
        assert_eq!(
            parse_cli_args_from(
                ["graupel", "--config", "foo.toml"].iter().copied(),
                |_| Err(std::env::VarError::NotPresent)
            ),
            Ok(CliAction::Run(PathBuf::from("foo.toml")))
        );

        // Missing config arg
        assert!(
            parse_cli_args_from(["graupel", "--config"].iter().copied(), |_| Err(
                std::env::VarError::NotPresent
            ))
            .is_err()
        );
    }

    #[tokio::test]
    async fn run_snapshot_loop_ticks_and_exits() {
        let running = Arc::new(AtomicBool::new(true));
        let (snapshot_tx, mut snapshot_rx) = watch::channel(Vec::new());
        let snapshot_store = Arc::new(std::sync::Mutex::new(SnapshotStore::new()));

        snapshot_store
            .lock()
            .unwrap()
            .upsert_dis("test-id".to_string(), "test-packet".to_string());

        let running_clone = Arc::clone(&running);
        let store_clone = Arc::clone(&snapshot_store);

        let handle = tokio::spawn(async move {
            run_snapshot_loop(
                running_clone,
                Duration::from_millis(10), // fast tick for test
                snapshot_tx,
                store_clone,
            )
            .await;
        });

        // wait for the loop to publish the initial snapshot
        snapshot_rx
            .changed()
            .await
            .expect("should receive snapshot tick");

        assert_eq!(
            snapshot_rx.borrow().len(),
            1,
            "snapshot loop should update channel with map contents"
        );

        // signal exit and wait for it to stop
        running.store(false, Ordering::Relaxed);

        // Wait another tick duration to ensure the while condition is re-evaluated
        tokio::time::sleep(Duration::from_millis(20)).await;

        handle.await.expect("snapshot loop task panicked");
    }

    #[test]
    fn snapshot_store_ignores_transient_detections_and_namespaces_uci_state() {
        let mut store = SnapshotStore::new();

        // 1. Coexistence of PositionReport, SystemStatus, and NavigationReport for the same SystemID.UUID
        let position_payload = include_str!("../sleet/tests/fixtures/uci/v2_5/PositionReport.json");
        let sys_payload = include_str!("../sleet/tests/fixtures/uci/v2_5/SystemStatus.json");
        let nav_payload = include_str!("../sleet/tests/fixtures/uci/v2_5/NavigationReport.json");

        for (msg_type, payload) in [
            ("PositionReport", position_payload),
            ("SystemStatus", sys_payload),
            ("NavigationReport", nav_payload),
        ] {
            let packet = process_uci_payload("sid", payload, msg_type, None)
                .expect("should handle")
                .expect("should translate");
            let json_str = serde_json::to_string(&packet).expect("serialize");
            apply_uci_packet_to_snapshot(&mut store, msg_type, &packet, json_str);
        }

        assert_eq!(
            store.uci_entries.len(),
            3,
            "PositionReport, SystemStatus, and NavigationReport for the same SystemID UUID must coexist"
        );

        // 2. Coexistence of SubsystemStatus, ESM_Activity, and PO_Activity for the same SubsystemID.UUID
        let sub_payload = include_str!("../sleet/tests/fixtures/uci/v2_5/SubsystemStatus.json");
        let esm_payload = include_str!("../sleet/tests/fixtures/uci/v2_5/ESM_Activity.json");
        let po_activity_payload = include_str!("../sleet/tests/fixtures/uci/v2_5/PO_Activity.json");

        for (msg_type, payload) in [
            ("SubsystemStatus", sub_payload),
            ("ESM_Activity", esm_payload),
            ("PO_Activity", po_activity_payload),
        ] {
            let packet = process_uci_payload("sid", payload, msg_type, None)
                .expect("should handle")
                .expect("should translate");
            let json_str = serde_json::to_string(&packet).expect("serialize");
            apply_uci_packet_to_snapshot(&mut store, msg_type, &packet, json_str);
        }

        assert_eq!(
            store.uci_entries.len(),
            6,
            "SubsystemStatus, ESM_Activity, and PO_Activity for the same SubsystemID UUID must coexist"
        );

        // 3. Targeted removal of ESM_Activity via ObjectState::Removed must not remove SubsystemStatus or PO_Activity,
        // even when subscription message_name is "Unknown".
        let mut esm_removed_val: serde_json::Value =
            serde_json::from_str(esm_payload).expect("valid ESM JSON");
        esm_removed_val["ESM_Activity"]["ObjectState"] = serde_json::json!("REMOVED");
        let esm_removed_str = serde_json::to_string(&esm_removed_val).expect("serialize");
        let esm_delete_packet = process_uci_payload("sid", &esm_removed_str, "Unknown", None)
            .expect("should handle")
            .expect("should translate");
        let esm_delete_json = serde_json::to_string(&esm_delete_packet).expect("serialize");
        let resolved_type = canonical_uci_type_from_payload(&esm_removed_str, "Unknown");
        apply_uci_packet_to_snapshot(
            &mut store,
            resolved_type,
            &esm_delete_packet,
            esm_delete_json,
        );

        assert_eq!(store.uci_entries.len(), 5);
        assert!(
            !store
                .uci_entries
                .contains_key("uci-ESM_Activity-550e8400-e29b-41d4-a716-446655440000")
        );
        assert!(
            store
                .uci_entries
                .contains_key("uci-SubsystemStatus-550e8400-e29b-41d4-a716-446655440000")
        );
        assert!(
            store
                .uci_entries
                .contains_key("uci-PO_Activity-550e8400-e29b-41d4-a716-446655440000")
        );

        // 4. Thousands of transient SignalReport, ObservationMeasurementReport, and OperatorNotification
        // messages must not grow the reconnect snapshot.
        let sig_fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../sleet/tests/fixtures/uci/v2_5/SignalReport.json"
        ))
        .expect("valid SignalReport JSON");
        let op_fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../sleet/tests/fixtures/uci/v2_5/OperatorNotification.json"
        ))
        .expect("valid OperatorNotification JSON");

        for i in 0..1000 {
            let mut sig_val = sig_fixture.clone();
            sig_val["SignalReport"]["MessageData"]["SignalReportID"]["UUID"] =
                serde_json::json!(format!("00000000-0000-4000-8000-{i:012x}"));
            let sig_str = serde_json::to_string(&sig_val).expect("serialize");
            let sig_pkt = process_uci_payload("sid", &sig_str, "SignalReport", None)
                .expect("should handle")
                .expect("should translate");
            let sig_json = serde_json::to_string(&sig_pkt).expect("serialize");
            apply_uci_packet_to_snapshot(&mut store, "SignalReport", &sig_pkt, sig_json);

            let mut op_val = op_fixture.clone();
            op_val["OperatorNotification"]["MessageData"]["OperatorNotificationID"]["UUID"] =
                serde_json::json!(format!("11111111-0000-4000-8000-{i:012x}"));
            let op_str = serde_json::to_string(&op_val).expect("serialize");
            let op_pkt = process_uci_payload("sid", &op_str, "OperatorNotification", None)
                .expect("should handle")
                .expect("should translate");
            let op_json = serde_json::to_string(&op_pkt).expect("serialize");
            apply_uci_packet_to_snapshot(&mut store, "OperatorNotification", &op_pkt, op_json);
        }

        assert_eq!(
            store.uci_entries.len(),
            5,
            "Transient detection and notification messages must never enter the reconnect snapshot"
        );

        // 5. Dirty tracking only publishes when state changed
        let (tx, mut rx) = watch::channel(Vec::new());
        let mutex_store = std::sync::Mutex::new(store);
        update_snapshot(&tx, &mutex_store);
        assert!(rx.has_changed().expect("watch open"));
        assert_eq!(rx.borrow_and_update().len(), 5);

        update_snapshot(&tx, &mutex_store);
        assert!(
            !rx.has_changed().expect("watch open"),
            "unchanged snapshot store must not re-clone or re-publish"
        );

        // 6. Hard capacity cap evicts oldest entry within a domain without evicting the other domain
        let mut capped_store = SnapshotStore::with_max_entries(3);
        capped_store.upsert_dis("dis-1-1-1".to_string(), "dis-pkt-1".to_string());
        capped_store.upsert_uci("k1".to_string(), "p1".to_string());
        capped_store.upsert_uci("k2".to_string(), "p2".to_string());
        capped_store.upsert_uci("k3".to_string(), "p3".to_string());
        // Refresh k1 so k2 is now the oldest UCI entry
        capped_store.upsert_uci("k1".to_string(), "p1-updated".to_string());
        capped_store.upsert_uci("k4".to_string(), "p4".to_string());

        assert_eq!(capped_store.uci_entries.len(), 3);
        assert!(capped_store.uci_entries.contains_key("k1"));
        assert!(
            !capped_store.uci_entries.contains_key("k2"),
            "oldest UCI entry k2 should be evicted when max_entries_per_domain is exceeded"
        );
        assert!(capped_store.uci_entries.contains_key("k3"));
        assert!(capped_store.uci_entries.contains_key("k4"));
        assert!(
            capped_store.dis_entries.contains_key("dis-1-1-1"),
            "UCI churn must never evict active DIS truth entries"
        );
    }

    #[test]
    fn test_process_uci_payload_handles_malformed_json_without_panic() {
        let result = process_uci_payload("test-sid", "{ invalid json }", "Unknown", None);
        assert!(result.is_none(), "Expected None for malformed JSON");
    }

    #[test]
    fn test_process_uci_payload_handles_json_array_without_panic() {
        let result = process_uci_payload("test-sid", r#"["Unexpected", "Array"]"#, "Unknown", None);
        assert!(result.is_none(), "Expected None for JSON array input");
    }

    #[test]
    fn recv_error_still_runs_reap_expiry_and_snapshot_prune() {
        let mut registry = EntityRegistry::new();
        let (dis_tx, mut dis_rx) = tokio::sync::mpsc::channel(1024);

        let reapable_entity = EntityStateBuilder::new()
            .with_entity_id(EntityId::new(1, 2, 3))
            .with_location(Location::new(10.0, 20.0, 30.0))
            .build();
        let reapable_id = format_entity_id(1, 2, 3);

        let reapable_seen_at = Instant::now()
            .checked_sub(Duration::from_secs(10))
            .expect("subtracting ten seconds should be valid for current instant");
        registry.update(&reapable_entity, 123, reapable_seen_at);

        let (broadcast_tx, _broadcast_rx) = broadcast::channel(8);

        process_receive_result(
            Err(anyhow::anyhow!("synthetic receive error")),
            1,
            &mut registry,
            Duration::from_secs(1),
            &broadcast_tx,
            &dis_tx,
        );

        assert!(
            registry.is_empty(),
            "reapable entity should be expired on error path"
        );
        let msg = dis_rx.try_recv().expect("should emit delete over channel");
        assert_eq!(msg.0, reapable_id);
        assert!(msg.1.is_none());
    }

    #[test]
    fn test_observation_measurement_report_dropped_without_los_az_el() {
        // The sleet fixture deliberately lacks MeasurementKinematics
        let payload =
            include_str!("../sleet/tests/fixtures/uci/v2_5/ObservationMeasurementReport.json");
        let result =
            super::process_uci_payload("test-sid", payload, "ObservationMeasurementReport", None);
        assert!(
            result.is_none(),
            "Expected OMR missing LosAzEl to be dropped"
        );
    }
}
