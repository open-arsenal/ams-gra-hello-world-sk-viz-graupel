//! Configuration structures and parsing for Graupel.

use std::path::Path;

use anyhow::{Context, bail};
use serde::Deserialize;
use sleet_types::owp::validate_identifier;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

use crate::exercise_filter::configured_exercise_id_u8;

/// Top-level configuration loaded from a TOML file.
#[derive(Debug, Clone, Deserialize)]
pub struct GraupelConfig {
    /// Logging format ("text" or "json").
    #[serde(default = "default_log_format")]
    pub log_format: String,
    /// Configure component identity and `UUIDv5` generation.
    #[serde(default)]
    pub identity: IdentityConfig,
    /// Configure DIS input transport and exercise selection.
    pub dis: DisConfig,
    /// Configure WebSocket output transport.
    pub websocket: WsConfig,
    /// Configure LA-CAL client connection settings.
    #[serde(rename = "la-cal")]
    pub la_cal: LaCalConfig,
    /// Entity registry lifecycle configuration.
    #[serde(default)]
    pub registry: RegistryConfig,
    /// Health endpoint listener configuration.
    #[serde(default)]
    pub health: HealthConfig,
}

impl GraupelConfig {
    /// Load and parse a TOML config file.
    pub fn from_file(path: &Path) -> anyhow::Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading config file: {}", path.display()))?;
        let parsed: Self = toml::from_str(&text)
            .with_context(|| format!("parsing config file: {}", path.display()))?;
        parsed.validate()?;
        Ok(parsed)
    }

    /// Validate cross-field and protocol compatibility constraints.
    pub fn validate(&self) -> anyhow::Result<()> {
        if self.log_format != "text" && self.log_format != "json" {
            bail!(
                "invalid log_format='{}' (must be 'text' or 'json')",
                self.log_format
            );
        }

        if let Some(ns_uuid) = &self.identity.namespace_uuid {
            uuid::Uuid::parse_str(ns_uuid).context("invalid identity.namespace_uuid format")?;
        }

        if let Some(sys_uuid) = &self.identity.system_uuid {
            uuid::Uuid::parse_str(sys_uuid).context("invalid identity.system_uuid format")?;
        }

        if let Some(sub_uuid) = &self.identity.subsystem_uuid {
            uuid::Uuid::parse_str(sub_uuid).context("invalid identity.subsystem_uuid format")?;
        }

        configured_exercise_id_u8(self.dis.exercise_id)
            .context("validating dis.exercise_id compatibility")?;

        let la_cal_request = self
            .la_cal
            .ws_url
            .as_str()
            .into_client_request()
            .with_context(|| {
                format!(
                    "validating la-cal.ws_url '{}': expected WebSocket URL",
                    self.la_cal.ws_url
                )
            })?;
        if la_cal_request.uri().scheme_str() != Some("ws") {
            bail!(
                "invalid la-cal.ws_url='{}' (must use ws:// scheme)",
                self.la_cal.ws_url
            );
        }

        if !validate_identifier(&self.la_cal.service_id) {
            bail!(
                "invalid la-cal.service_id='{}' (must be a valid OWP identifier)",
                self.la_cal.service_id
            );
        }

        if self.la_cal.service_status_interval_secs == 0 {
            bail!("invalid la-cal.service_status_interval_secs=0 (must be > 0)");
        }

        if self.websocket.channel_capacity == 0 {
            bail!("invalid websocket.channel_capacity=0 (must be > 0)");
        }

        if !(MIN_REAP_TIMEOUT_SECS..=MAX_REAP_TIMEOUT_SECS)
            .contains(&self.registry.reap_timeout_secs)
        {
            bail!(
                "invalid registry.reap_timeout_secs={} (must be in {}..={})",
                self.registry.reap_timeout_secs,
                MIN_REAP_TIMEOUT_SECS,
                MAX_REAP_TIMEOUT_SECS
            );
        }

        Ok(())
    }
}

/// DIS network and exercise configuration.
#[derive(Debug, Clone, Deserialize)]
pub struct DisConfig {
    /// Multicast group address (e.g. `"239.1.2.3"`).
    pub multicast_addr: String,
    /// UDP port.
    pub port: u16,
    /// DIS exercise ID.
    pub exercise_id: u16,
    /// Local interface address for multicast join (e.g. "127.0.0.1" for loopback,
    /// "0.0.0.0" or omit for OS default). Must match the sender's `multicast_iface`.
    pub multicast_iface: Option<String>,
}

/// WebSocket server bind address and port.
#[derive(Debug, Clone, Deserialize)]
pub struct WsConfig {
    /// Bind address (default `"127.0.0.1"`; overridden by `GRAUPEL_WS_ADDRESS`).
    #[serde(default = "default_bind_address")]
    pub address: String,
    /// TCP port.
    pub port: u16,
    /// WebSocket live broadcast channel capacity.
    #[serde(default = "default_ws_channel_capacity")]
    pub channel_capacity: usize,
}

impl WsConfig {
    /// Resolve the WebSocket listener bind address, checking `GRAUPEL_WS_ADDRESS` first.
    pub fn resolve_address(&self, env_addr: Option<String>) -> anyhow::Result<String> {
        resolve_bind_address(&self.address, env_addr, "GRAUPEL_WS_ADDRESS")
    }
}

const fn default_ws_channel_capacity() -> usize {
    crate::ws_server::DEFAULT_CHANNEL_CAPACITY
}

/// LA-CAL client connection and handshake configuration.
#[derive(Debug, Clone, Deserialize)]
pub struct LaCalConfig {
    /// WebSocket URL for the LA-CAL OWP endpoint.
    pub ws_url: String,
    /// OWP service identifier used during INIT negotiation.
    pub service_id: String,
    /// List of topics to subscribe to.
    #[serde(default)]
    pub subscriptions: Vec<LaCalSubscription>,
    /// Interval in seconds between periodic UCI `ServiceStatus` publications.
    /// Default: 5
    #[serde(default = "default_service_status_interval_secs")]
    pub service_status_interval_secs: u64,
}

const fn default_service_status_interval_secs() -> u64 {
    crate::service_status::DEFAULT_PUBLISH_INTERVAL_SECS
}

/// A single LA-CAL subscription definition.
#[derive(Debug, Clone, Deserialize)]
pub struct LaCalSubscription {
    /// The stream ID (e.g., "s1").
    pub sid: String,
    /// The message name expected on this topic (e.g., "`SystemStatus`").
    pub message_name: String,
    /// The LA-CAL topic string (e.g., "mission.system-status").
    pub topic: String,
}

/// Health endpoint listener configuration.
#[derive(Debug, Clone, Deserialize)]
pub struct HealthConfig {
    /// Enable or disable the health HTTP listener.
    #[serde(default = "default_health_enabled")]
    pub enabled: bool,
    /// Bind address for health/readiness/status endpoints (default `"127.0.0.1"`;
    /// overridden by `GRAUPEL_HEALTH_ADDRESS`).
    #[serde(default = "default_bind_address")]
    pub address: String,
    /// Bind port for health/readiness/status endpoints. Overridden by `GRAUPEL_HEALTH_PORT` env var.
    pub port: Option<u16>,
}

/// Entity registry lifecycle configuration.
#[derive(Debug, Clone, Deserialize)]
pub struct RegistryConfig {
    /// Seconds before an entity with no updates is reaped and expired.
    /// Default: 30
    #[serde(default = "default_reap_timeout")]
    pub reap_timeout_secs: u64,
}

const MIN_REAP_TIMEOUT_SECS: u64 = 1;
const MAX_REAP_TIMEOUT_SECS: u64 = 3600;

fn default_log_format() -> String {
    "text".to_string()
}

const fn default_health_enabled() -> bool {
    true
}

fn default_bind_address() -> String {
    "127.0.0.1".to_string()
}

fn resolve_bind_address(
    configured: &str,
    env_addr: Option<String>,
    env_var: &str,
) -> anyhow::Result<String> {
    if let Some(raw) = env_addr
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
    {
        raw.parse::<std::net::Ipv4Addr>()
            .map_err(|_| anyhow::anyhow!("invalid IPv4 address in {env_var}: {raw}"))?;
        Ok(raw)
    } else {
        Ok(configured.to_string())
    }
}

const fn default_reap_timeout() -> u64 {
    30
}

/// Component identity configuration for `UUIDv5` generation.
#[derive(Debug, Clone, Deserialize)]
pub struct IdentityConfig {
    /// The Namespace UUID used as the `UUIDv5` realm. Falls back to `GRAUPEL_NAMESPACE_UUID` env var, then a hardcoded default.
    pub namespace_uuid: Option<String>,
    /// The System name used to generate the `SystemID` `UUIDv5`.
    #[serde(default = "default_system_name")]
    pub system_name: String,
    /// The Subsystem name used to generate the `SubsystemID` `UUIDv5`.
    #[serde(default = "default_subsystem_name")]
    pub subsystem_name: String,
    /// Explicit override for the System UUID (legacy).
    pub system_uuid: Option<String>,
    /// Explicit override for the Subsystem UUID (legacy).
    pub subsystem_uuid: Option<String>,
    /// Optional mission name. Used to derive a `MissionID` for filtering.
    pub mission_name: Option<String>,
}

impl IdentityConfig {
    /// Resolve the full set of `UUIDv5` identifiers, accepting optional environment variable overrides.
    ///
    /// Returns a tuple of `(namespace_uuid, system_uuid, subsystem_uuid, mission_uuid)`.
    pub fn resolve_uuids(
        &self,
        env_namespace: Option<String>,
        env_mission: Option<String>,
    ) -> anyhow::Result<(uuid::Uuid, uuid::Uuid, uuid::Uuid, Option<uuid::Uuid>)> {
        let namespace_uuid_str = env_namespace
            .or_else(|| self.namespace_uuid.clone())
            .unwrap_or_else(|| "507e1ce1-1111-4444-8888-507e1ce11111".to_string());

        let namespace_uuid =
            uuid::Uuid::parse_str(&namespace_uuid_str).context("invalid namespace_uuid format")?;

        let system_uuid = match &self.system_uuid {
            Some(explicit) => {
                uuid::Uuid::parse_str(explicit).context("invalid system_uuid format")?
            }
            None => uuid::Uuid::new_v5(&namespace_uuid, self.system_name.as_bytes()),
        };

        let subsystem_uuid = match &self.subsystem_uuid {
            Some(explicit) => {
                uuid::Uuid::parse_str(explicit).context("invalid subsystem_uuid format")?
            }
            None => uuid::Uuid::new_v5(&namespace_uuid, self.subsystem_name.as_bytes()),
        };

        let mission_name_str = env_mission.or_else(|| self.mission_name.clone());

        let mission_uuid = mission_name_str
            .as_ref()
            .map(|name| uuid::Uuid::new_v5(&namespace_uuid, name.as_bytes()));

        Ok((namespace_uuid, system_uuid, subsystem_uuid, mission_uuid))
    }
}

fn default_system_name() -> String {
    "supercell".to_string()
}

fn default_subsystem_name() -> String {
    "supercell.subsystem.graupel".to_string()
}

impl Default for IdentityConfig {
    fn default() -> Self {
        Self {
            namespace_uuid: None,
            system_name: default_system_name(),
            subsystem_name: default_subsystem_name(),
            system_uuid: None,
            subsystem_uuid: None,
            mission_name: None,
        }
    }
}

impl HealthConfig {
    /// Resolve the health listener bind address, checking `GRAUPEL_HEALTH_ADDRESS` first.
    pub fn resolve_address(&self, env_addr: Option<String>) -> anyhow::Result<String> {
        resolve_bind_address(&self.address, env_addr, "GRAUPEL_HEALTH_ADDRESS")
    }

    /// Resolve the health listener port by checking an optional environment variable first,
    /// falling back to the configured port.
    pub fn resolve_port(&self, env_port: Option<String>) -> anyhow::Result<u16> {
        if let Some(port_str) = env_port {
            port_str
                .parse::<u16>()
                .map_err(|_| anyhow::anyhow!("invalid port in GRAUPEL_HEALTH_PORT: {port_str}"))
        } else if let Some(p) = self.port {
            Ok(p)
        } else {
            anyhow::bail!(
                "health port must be configured via GRAUPEL_HEALTH_PORT or in the config file"
            )
        }
    }
}

impl Default for HealthConfig {
    fn default() -> Self {
        Self {
            enabled: default_health_enabled(),
            address: default_bind_address(),
            port: None,
        }
    }
}

impl Default for RegistryConfig {
    fn default() -> Self {
        Self {
            reap_timeout_secs: default_reap_timeout(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_health_port_precedence() {
        let config_with_port = HealthConfig {
            enabled: true,
            address: default_bind_address(),
            port: Some(8080),
        };

        let config_without_port = HealthConfig {
            enabled: true,
            address: default_bind_address(),
            port: None,
        };

        // 1. ENV overrides Config
        assert_eq!(
            config_with_port
                .resolve_port(Some("9090".to_string()))
                .unwrap(),
            9090
        );

        // 2. Config used when ENV missing
        assert_eq!(config_with_port.resolve_port(None).unwrap(), 8080);

        // 3. ENV used when Config missing
        assert_eq!(
            config_without_port
                .resolve_port(Some("9090".to_string()))
                .unwrap(),
            9090
        );

        // 4. Failure when both missing
        assert!(config_without_port.resolve_port(None).is_err());

        // 5. Failure when ENV is invalid
        assert!(
            config_with_port
                .resolve_port(Some("invalid".to_string()))
                .is_err()
        );

        // 6. Default bind addresses are loopback and accept valid env overrides
        assert_eq!(HealthConfig::default().address, "127.0.0.1");
        assert_eq!(
            config_with_port
                .resolve_address(Some(" 0.0.0.0 ".to_string()))
                .unwrap(),
            "0.0.0.0"
        );
        assert_eq!(
            config_with_port
                .resolve_address(Some("   ".to_string()))
                .unwrap(),
            "127.0.0.1"
        );
        assert!(
            config_with_port
                .resolve_address(Some("not-an-ip".to_string()))
                .is_err()
        );
        let ws = WsConfig {
            address: default_bind_address(),
            port: 21400,
            channel_capacity: default_ws_channel_capacity(),
        };
        assert_eq!(
            ws.resolve_address(Some("0.0.0.0".to_string())).unwrap(),
            "0.0.0.0"
        );
        assert!(ws.resolve_address(Some("not-an-ip".to_string())).is_err());
        assert!(ws.resolve_address(Some("::1".to_string())).is_err());
    }
}
