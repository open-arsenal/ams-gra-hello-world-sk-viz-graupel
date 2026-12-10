//! Build and periodically publish UCI v2.5 `ServiceStatus` messages over LA-CAL.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use sleet_client::{CalClient, InitOptions};
use sleet_types::uci::v2_5::{
    ClassificationEnum, HeaderType, MessageModeEnum, MissionIdType, OwnerProducerChoiceType,
    OwnerProducerEnum, SecurityInformationType, ServiceIdType, ServiceStateEnum, ServiceStatusMdt,
    ServiceStatusMt, SystemIdType, UciMessage,
};
use tokio::sync::watch;
use uuid::Uuid;

const SERVICE_STATUS_TOPIC: &str = "mission.service-status";

const UCI_SCHEMA_VERSION: &str = "002.5.0";

/// Default interval in seconds between periodic `ServiceStatus` publications.
pub const DEFAULT_PUBLISH_INTERVAL_SECS: u64 = 5;

const INITIAL_PUBLISH_DELAY: Duration = Duration::from_millis(500);
const INITIAL_RECONNECT_BACKOFF: Duration = Duration::from_secs(1);
const MAX_RECONNECT_BACKOFF: Duration = Duration::from_secs(30);

/// Identity fields used to construct Graupel's UCI `ServiceStatus` messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceStatusIdentity {
    /// `UUIDv5` namespace UUID for deriving deterministic service IDs.
    pub namespace_uuid: Uuid,
    /// `SystemID` UUID advertised in `MessageHeader.SystemID`.
    pub system_uuid: Uuid,
    /// Optional `MissionID` UUID advertised in `MessageHeader.MissionID`.
    pub mission_uuid: Option<Uuid>,
    /// Optional human-readable mission label paired with `mission_uuid`.
    pub mission_name: Option<String>,
    /// OWP service identifier (for example, `"graupel"`).
    pub service_id: String,
}

impl ServiceStatusIdentity {
    /// Compute the deterministic `UUIDv5` `ServiceID` for this service.
    pub fn service_uuid(&self) -> Uuid {
        Uuid::new_v5(&self.namespace_uuid, self.service_id.as_bytes())
    }
}

/// Configuration for the sibling `ServiceStatus` publisher task.
#[derive(Debug, Clone)]
pub struct ServiceStatusPublisherConfig {
    /// LA-CAL WebSocket URL (`ws://...`).
    pub ws_url: String,
    /// Resolved component identity fields.
    pub identity: ServiceStatusIdentity,
    /// Interval between periodic publications.
    pub publish_interval: Duration,
    /// Process startup timestamp used to compute `TimeUp`.
    pub started_at: Instant,
    /// Readiness flag tracked by Graupel's health endpoints.
    pub ready: Arc<AtomicBool>,
    /// Main LA-CAL subscriber connectivity flag.
    pub subscriber_healthy: Arc<AtomicBool>,
}

/// Resolve the UCI `ServiceState` from Graupel's readiness and subscriber health flags.
fn resolve_service_state(ready: bool, subscriber_healthy: bool) -> ServiceStateEnum {
    if ready && subscriber_healthy {
        ServiceStateEnum::Normal
    } else {
        ServiceStateEnum::Degraded
    }
}

/// Format a `SystemTime` as an RFC-3339 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`).
fn format_rfc3339_utc(now: SystemTime) -> String {
    let secs_since_epoch = now.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());

    let days_since_epoch = i64::try_from(secs_since_epoch / 86_400).unwrap_or(0);
    let secs_of_day = secs_since_epoch % 86_400;
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;

    // Howard Hinnant's civil_from_days algorithm (days since 1970-01-01).
    let z = days_since_epoch + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Build a UCI v2.5 `ServiceStatusMt` message payload for Graupel.
fn build_service_status(
    identity: &ServiceStatusIdentity,
    uptime: Duration,
    service_state: ServiceStateEnum,
    timestamp: SystemTime,
) -> ServiceStatusMt {
    let service_id = ServiceIdType {
        uuid: identity.service_uuid().to_string(),
        descriptive_label: Some(identity.service_id.clone()),
        service_version: None,
    };

    let security_information = SecurityInformationType {
        classification: ClassificationEnum::U,
        owner_producer: vec![OwnerProducerChoiceType::GovernmentIdentifier {
            government_identifier: OwnerProducerEnum::Usa,
        }],
        joint: None,
        sci_controls: Vec::new(),
        sar_identifier: Vec::new(),
        atomic_energy_markings: Vec::new(),
        dissemination_controls: Vec::new(),
        display_only_to: Vec::new(),
        fgi_source_open: Vec::new(),
        fgi_source_protected: Vec::new(),
        releasable_to: Vec::new(),
        non_ic_markings: Vec::new(),
        classified_by: None,
        compilation_reason: None,
        derivatively_classified_by: None,
        classification_reason: None,
        non_us_controls: Vec::new(),
        derived_from: None,
        declass_date: None,
        declass_event: None,
        declass_exception: Vec::new(),
        has_approximate_markings: None,
        high_water_nato: Vec::new(),
        cui_basic: Vec::new(),
        cui_specified: Vec::new(),
        cui_decontrol_date: None,
        cui_decontrol_event: None,
        cui_controlled_by: None,
        cui_controlled_by_office: None,
        cui_poc: None,
        second_banner_line: Vec::new(),
        handle_via_channels: None,
    };

    let message_header = HeaderType {
        system_id: SystemIdType {
            uuid: identity.system_uuid.to_string(),
            descriptive_label: None,
        },
        timestamp: format_rfc3339_utc(timestamp),
        schema_version: UCI_SCHEMA_VERSION.to_owned(),
        mode: MessageModeEnum::Simulation,
        service_id: Some(service_id.clone()),
        mission_id: identity.mission_uuid.map(|uuid| MissionIdType {
            uuid: uuid.to_string(),
            descriptive_label: identity.mission_name.clone(),
            version: None,
        }),
    };

    let message_data = ServiceStatusMdt {
        service_id,
        time_up: format!("PT{}S", uptime.as_secs()),
        service_state,
        service_state_reason: Vec::new(),
        predicted_service_state: Vec::new(),
        enabled_settings: Vec::new(),
        supported_settings: Vec::new(),
    };

    ServiceStatusMt {
        security_information,
        message_header,
        message_data,
    }
}

fn next_backoff(current: Duration) -> Duration {
    current
        .checked_mul(2)
        .map_or(MAX_RECONNECT_BACKOFF, |d| d.min(MAX_RECONNECT_BACKOFF))
}

async fn sleep_or_shutdown(duration: Duration, shutdown_rx: &mut watch::Receiver<bool>) -> bool {
    tokio::select! {
        () = tokio::time::sleep(duration) => false,
        _ = shutdown_rx.wait_for(|v| *v) => true,
    }
}

/// Run the sibling LA-CAL `ServiceStatus` publisher task until shutdown is signaled.
///
/// Uses a dedicated verbose `CalClient` connection separate from the subscriber
/// client so `publish()` never races with incoming `MSG` frames.
pub async fn run_service_status_publisher(
    config: ServiceStatusPublisherConfig,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    let mut backoff = INITIAL_RECONNECT_BACKOFF;
    let publish_interval = config.publish_interval.max(Duration::from_millis(1));

    'outer: while !*shutdown_rx.borrow() {
        tracing::info!(
            ws_url = %config.ws_url,
            service_id = %config.identity.service_id,
            topic = SERVICE_STATUS_TOPIC,
            "connecting ServiceStatus publisher to LA-CAL"
        );

        let options = InitOptions {
            verbose: true,
            ..InitOptions::default()
        };

        let connect_result = tokio::select! {
            result = CalClient::connect_with_options(
                &config.ws_url,
                &config.identity.service_id,
                options,
            ) => result,
            _ = shutdown_rx.wait_for(|v| *v) => break 'outer,
        };

        let mut client = match connect_result {
            Ok(client) => client,
            Err(error) => {
                tracing::warn!(
                    error = %error,
                    ws_url = %config.ws_url,
                    backoff_secs = backoff.as_secs(),
                    "failed to connect ServiceStatus publisher to LA-CAL"
                );
                if sleep_or_shutdown(backoff, &mut shutdown_rx).await {
                    break 'outer;
                }
                backoff = next_backoff(backoff);
                continue;
            }
        };

        tracing::info!(
            ws_url = %config.ws_url,
            topic = SERVICE_STATUS_TOPIC,
            interval_secs = publish_interval.as_secs(),
            "ServiceStatus publisher connected to LA-CAL"
        );

        let mut interval = tokio::time::interval_at(
            tokio::time::Instant::now() + INITIAL_PUBLISH_DELAY,
            publish_interval,
        );
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        while !*shutdown_rx.borrow() {
            let should_shutdown = tokio::select! {
                _ = interval.tick() => false,
                _ = shutdown_rx.wait_for(|v| *v) => true,
            };
            if should_shutdown {
                break 'outer;
            }

            let state = resolve_service_state(
                config.ready.load(Ordering::Relaxed),
                config.subscriber_healthy.load(Ordering::Relaxed),
            );
            let status = build_service_status(
                &config.identity,
                config.started_at.elapsed(),
                state,
                SystemTime::now(),
            );
            let envelope = UciMessage::ServiceStatus(status);

            let publish_result = tokio::select! {
                result = client.publish(SERVICE_STATUS_TOPIC, &envelope) => result,
                _ = shutdown_rx.wait_for(|v| *v) => break 'outer,
            };

            match publish_result {
                Ok(()) => {
                    backoff = INITIAL_RECONNECT_BACKOFF;
                    tracing::debug!(topic = SERVICE_STATUS_TOPIC, "published UCI ServiceStatus");
                }
                Err(error) => {
                    tracing::warn!(
                        error = %error,
                        topic = SERVICE_STATUS_TOPIC,
                        backoff_secs = backoff.as_secs(),
                        "failed to publish UCI ServiceStatus; reconnecting"
                    );
                    if sleep_or_shutdown(backoff, &mut shutdown_rx).await {
                        break 'outer;
                    }
                    backoff = next_backoff(backoff);
                    break;
                }
            }
        }
    }

    tracing::info!("LA-CAL ServiceStatus publisher loop exited");
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use futures_util::{SinkExt, StreamExt};
    use serde_json::Value;
    use sleet_types::uci::v2_5::{ServiceStateEnum, ServiceStatusMt, UciMessage};
    use tokio::net::TcpListener;
    use tokio::sync::{mpsc, watch};
    use tokio_tungstenite::accept_hdr_async;
    use tokio_tungstenite::tungstenite::Message;
    use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};
    use uuid::Uuid;

    use super::{
        INITIAL_RECONNECT_BACKOFF, MAX_RECONNECT_BACKOFF, SERVICE_STATUS_TOPIC,
        ServiceStatusIdentity, ServiceStatusPublisherConfig, UCI_SCHEMA_VERSION,
        build_service_status, format_rfc3339_utc, next_backoff, resolve_service_state,
        run_service_status_publisher,
    };
    use crate::uci_czml::translate_service_status;

    const DEFAULT_NAMESPACE: &str = "507e1ce1-1111-4444-8888-507e1ce11111";
    const EXPECTED_GRAUPEL_SERVICE_UUID: &str = "ec3426c5-33b0-583e-a563-85970ff2e5f7";

    fn sample_identity(mission_name: Option<&str>) -> ServiceStatusIdentity {
        let namespace_uuid = Uuid::parse_str(DEFAULT_NAMESPACE).expect("valid default namespace");
        let system_uuid = Uuid::new_v5(&namespace_uuid, b"supercell");
        let mission_uuid = mission_name.map(|name| Uuid::new_v5(&namespace_uuid, name.as_bytes()));
        ServiceStatusIdentity {
            namespace_uuid,
            system_uuid,
            mission_uuid,
            mission_name: mission_name.map(str::to_owned),
            service_id: "graupel".to_owned(),
        }
    }

    fn unix_secs(secs: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(secs)
    }

    #[test]
    fn service_status_serializes_with_root_key_and_round_trips() {
        let identity = sample_identity(Some("alpha-mission"));
        let timestamp = unix_secs(1_767_225_600); // 2026-01-01T00:00:00Z
        let status = build_service_status(
            &identity,
            Duration::from_secs(42),
            ServiceStateEnum::Normal,
            timestamp,
        );

        let envelope = UciMessage::ServiceStatus(status.clone());
        let json_str = serde_json::to_string(&envelope).expect("serialize ServiceStatus envelope");
        let root: Value = serde_json::from_str(&json_str).expect("parse JSON root");

        let obj = root.as_object().expect("root should be a JSON object");
        assert_eq!(obj.len(), 1, "envelope must have exactly one root key");
        let inner = obj
            .get("ServiceStatus")
            .expect("root key must be ServiceStatus");

        assert_eq!(inner["SecurityInformation"]["Classification"], "U");
        assert_eq!(
            inner["SecurityInformation"]["OwnerProducer"][0]["GovernmentIdentifier"],
            "USA"
        );
        assert_eq!(
            inner["MessageHeader"]["SystemID"]["UUID"],
            identity.system_uuid.to_string()
        );
        assert_eq!(
            inner["MessageHeader"]["ServiceID"]["UUID"],
            EXPECTED_GRAUPEL_SERVICE_UUID
        );
        assert_eq!(
            inner["MessageHeader"]["ServiceID"]["DescriptiveLabel"],
            "graupel"
        );
        assert_eq!(
            inner["MessageHeader"]["MissionID"]["UUID"],
            identity.mission_uuid.unwrap().to_string()
        );
        assert_eq!(
            inner["MessageHeader"]["MissionID"]["DescriptiveLabel"],
            "alpha-mission"
        );
        assert_eq!(inner["MessageHeader"]["Timestamp"], "2026-01-01T00:00:00Z");
        assert_eq!(inner["MessageHeader"]["SchemaVersion"], UCI_SCHEMA_VERSION);
        assert_eq!(inner["MessageHeader"]["Mode"], "SIMULATION");
        assert_eq!(
            inner["MessageData"]["ServiceID"]["UUID"],
            EXPECTED_GRAUPEL_SERVICE_UUID
        );
        assert_eq!(
            inner["MessageData"]["ServiceID"]["DescriptiveLabel"],
            "graupel"
        );
        assert_eq!(inner["MessageData"]["TimeUp"], "PT42S");
        assert_eq!(inner["MessageData"]["ServiceState"], "NORMAL");

        // Round-trip deserialize directly into ServiceStatusMt and UciMessage.
        let round_tripped_mt: ServiceStatusMt =
            serde_json::from_value(inner.clone()).expect("deserialize into ServiceStatusMt");
        assert_eq!(round_tripped_mt, status);

        let round_tripped_msg: UciMessage =
            serde_json::from_str(&json_str).expect("deserialize into UciMessage");
        assert_eq!(round_tripped_msg, UciMessage::ServiceStatus(status));

        let no_mission = build_service_status(
            &sample_identity(None),
            Duration::from_secs(10),
            ServiceStateEnum::Degraded,
            UNIX_EPOCH,
        );
        assert_eq!(no_mission.message_header.mission_id, None);
        assert_eq!(
            no_mission.message_data.service_state,
            ServiceStateEnum::Degraded
        );
    }

    #[test]
    fn translate_service_status_handles_emitted_message() {
        let identity = sample_identity(Some("mission-1"));
        let status = build_service_status(
            &identity,
            Duration::from_secs(15),
            ServiceStateEnum::Normal,
            SystemTime::now(),
        );

        let packet = translate_service_status(&status)
            .expect("translate_service_status should translate emitted ServiceStatusMt");

        assert_eq!(packet[0]["id"], "document");
        assert_eq!(
            packet[1]["id"],
            format!("uci-{EXPECTED_GRAUPEL_SERVICE_UUID}")
        );
        assert_eq!(packet[1]["properties"]["source"], "uci");
        assert_eq!(packet[1]["properties"]["message_type"], "ServiceStatus");
        assert_eq!(
            packet[1]["properties"]["primary_uuid"],
            EXPECTED_GRAUPEL_SERVICE_UUID
        );
        assert_eq!(
            packet[1]["properties"]["uci"]["ServiceStatus"]["MessageData"]["ServiceState"],
            "NORMAL"
        );
    }

    #[test]
    fn format_rfc3339_utc_handles_known_dates_and_leap_years() {
        assert_eq!(format_rfc3339_utc(UNIX_EPOCH), "1970-01-01T00:00:00Z");
        assert_eq!(
            format_rfc3339_utc(unix_secs(951_782_400)),
            "2000-02-29T00:00:00Z"
        );
        assert_eq!(
            format_rfc3339_utc(unix_secs(1_709_251_199)),
            "2024-02-29T23:59:59Z"
        );
        assert_eq!(
            format_rfc3339_utc(unix_secs(1_740_832_496)),
            "2025-03-01T12:34:56Z"
        );
        assert_eq!(
            format_rfc3339_utc(unix_secs(1_767_225_600)),
            "2026-01-01T00:00:00Z"
        );
    }

    #[test]
    fn resolve_service_state_and_backoff_behave_as_expected() {
        assert_eq!(resolve_service_state(true, true), ServiceStateEnum::Normal);
        assert_eq!(
            resolve_service_state(false, true),
            ServiceStateEnum::Degraded
        );
        assert_eq!(
            resolve_service_state(true, false),
            ServiceStateEnum::Degraded
        );
        assert_eq!(
            resolve_service_state(false, false),
            ServiceStateEnum::Degraded
        );

        let mut backoff = INITIAL_RECONNECT_BACKOFF;
        for _ in 0..10 {
            backoff = next_backoff(backoff);
        }
        assert_eq!(backoff, MAX_RECONNECT_BACKOFF);
    }

    #[tokio::test]
    #[allow(clippy::result_large_err)]
    async fn sibling_publisher_publishes_status_updates_and_stops_on_shutdown() {
        const INFO_FRAME: &str = "INFO {\"version\":\"1.0\",\"server_id\":\"mock\",\"uuids\":{\"system\":\"s\",\"service\":\"v\"},\"system_label\":\"mock\"}";

        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock OWP server");
        let addr = listener.local_addr().expect("resolve local addr");

        let (published_tx, mut published_rx) = mpsc::channel::<String>(8);

        let server_handle = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("accept client");
            let mut ws = accept_hdr_async(stream, |_: &Request, mut response: Response| {
                response.headers_mut().insert(
                    "Sec-WebSocket-Protocol",
                    "owp".parse().expect("valid subprotocol header"),
                );
                Ok(response)
            })
            .await
            .expect("websocket handshake");

            if let Some(Ok(Message::Text(init_frame))) = ws.next().await {
                assert!(init_frame.starts_with("INIT "));
                assert!(
                    init_frame.contains("\"verbose\":true"),
                    "publisher must use verbose mode: {init_frame}"
                );
                ws.send(Message::Text("+OK".into()))
                    .await
                    .expect("send INIT +OK");
                ws.send(Message::Text(INFO_FRAME.into()))
                    .await
                    .expect("send INFO");
            }

            while let Some(Ok(Message::Text(frame))) = ws.next().await {
                let text = frame.to_string();
                if let Some(payload) = text.strip_prefix(&format!("PUB {SERVICE_STATUS_TOPIC} ")) {
                    ws.send(Message::Text("+OK".into()))
                        .await
                        .expect("send PUB +OK");
                    let _ = published_tx.send(payload.to_owned()).await;
                }
            }
        });

        let ready = Arc::new(AtomicBool::new(true));
        let subscriber_healthy = Arc::new(AtomicBool::new(true));
        let (shutdown_tx, shutdown_rx) = watch::channel(false);

        let config = ServiceStatusPublisherConfig {
            ws_url: format!("ws://{addr}"),
            identity: sample_identity(Some("test-mission")),
            publish_interval: Duration::from_millis(25),
            started_at: Instant::now(),
            ready: Arc::clone(&ready),
            subscriber_healthy: Arc::clone(&subscriber_healthy),
        };

        let publisher_handle = tokio::spawn(run_service_status_publisher(config, shutdown_rx));

        let first_payload = tokio::time::timeout(Duration::from_secs(2), published_rx.recv())
            .await
            .expect("timed out waiting for first ServiceStatus")
            .expect("channel closed");
        let first_msg: UciMessage =
            serde_json::from_str(&first_payload).expect("valid UciMessage JSON");
        match first_msg {
            UciMessage::ServiceStatus(mt) => {
                assert_eq!(mt.message_data.service_state, ServiceStateEnum::Normal);
                assert_eq!(
                    mt.message_data.service_id.uuid,
                    EXPECTED_GRAUPEL_SERVICE_UUID
                );
            }
            other => panic!("expected ServiceStatus, got {other:?}"),
        }

        // Flip subscriber health to degraded and verify a Degraded status is emitted.
        subscriber_healthy.store(false, Ordering::Relaxed);
        let mut saw_degraded = false;
        for _ in 0..10 {
            let payload = tokio::time::timeout(Duration::from_secs(2), published_rx.recv())
                .await
                .expect("timed out waiting for follow-up ServiceStatus")
                .expect("channel closed");
            if let Ok(UciMessage::ServiceStatus(mt)) = serde_json::from_str::<UciMessage>(&payload)
                && mt.message_data.service_state == ServiceStateEnum::Degraded
            {
                saw_degraded = true;
                break;
            }
        }
        assert!(saw_degraded, "expected publisher to emit DEGRADED status");

        // Trigger clean shutdown and ensure task exits promptly.
        shutdown_tx.send(true).expect("send shutdown signal");
        tokio::time::timeout(Duration::from_secs(2), publisher_handle)
            .await
            .expect("publisher did not exit promptly on shutdown")
            .expect("publisher task panicked");

        server_handle.abort();
    }
}
