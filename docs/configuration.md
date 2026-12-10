# Configuration

Graupel reads configuration from a TOML file provided with `--config <path>`.

## Config File

| Key | Type | Required | Default | Description | Constraints / Valid values | Example |
|---|---|---|---|---|---|---|
| `log_format` | string | no | `"text"` | Format for application logs. | `"text"` or `"json"`. | `"json"` |

### `[identity]`

| Key | Type | Required | Default | Description | Constraints / Valid values | Example |
|---|---|---|---|---|---|---|
| `namespace_uuid` | string | no | env `GRAUPEL_NAMESPACE_UUID` or hardcoded fallback | Namespace UUID used as the `UUIDv5` realm for runtime generation. | Valid UUID string. | `"507e1ce1-1111-4444-8888-507e1ce11111"` |
| `mission_name` | string | no | env `GRAUPEL_MISSION_NAME` or disabled | Environment mission name. If provided, Graupel derives a `MissionID` (`UUIDv5(realm, mission_name)`) and filters incoming UCI messages to only those matching this Mission ID. | | |
| `system_name` | string | no | `"supercell"` | Identity string combined with the namespace to generate the component's `SystemID`. | Any string. | `"supercell"` |
| `subsystem_name` | string | no | `"supercell.subsystem.graupel"` | Identity string combined with the namespace to generate the component's `SubsystemID`. | Any string. | `"supercell.subsystem.graupel"` |
| `system_uuid` | string | no | auto-generated from namespace | Explicit override for the system UUID. | Valid UUID string. | `"550e8400-e29b-41d4-a716-446655440000"` |
| `subsystem_uuid` | string | no | auto-generated from namespace | Explicit override for the subsystem UUID. | Valid UUID string. | `"550e8400-e29b-41d4-a716-446655440001"` |

### `[dis]`

| Key | Type | Required | Default | Description | Constraints / Valid values | Example |
|---|---|---|---|---|---|---|
| `multicast_addr` | string (IPv4 address) | yes | — | DIS source address. Can be multicast or unicast. | Must parse as IPv4. Multicast range `224.0.0.0/4` is treated as multicast mode; other IPv4 addresses are treated as unicast mode. | `"239.1.2.3"` |
| `port` | integer (`u16`) | yes | — | UDP port Graupel listens on for DIS datagrams. | `0..=65535` (practical deployments typically use non-zero service ports). | `21100` |
| `exercise_id` | integer | yes | — | Exercise ID filter applied to DIS PDU headers. | Must be `0..=255` to match DIS header width (`u8`). Non-matching PDUs are dropped. | `1` |
| `multicast_iface` | string (IPv4 address) | no | mode-dependent | Local interface address used for multicast join or unicast bind behavior. | Must parse as IPv4 when set. If omitted in multicast mode, defaults to `0.0.0.0` (OS default interface). If omitted in unicast mode, defaults to `multicast_addr`. | `"0.0.0.0"`, `"127.0.0.1"` |

### `[websocket]`

| Key | Type | Required | Default | Description | Constraints / Valid values | Example |
|---|---|---|---|---|---|---|
| `address` | string | no | `"127.0.0.1"` | Bind address for the WebSocket server. Overridden by `GRAUPEL_WS_ADDRESS` (`0.0.0.0` in `Containerfile`). | Must be a valid address accepted by the OS for TCP bind. | `"127.0.0.1"` |
| `port` | integer (`u16`) | yes | — | WebSocket server port. | `0..=65535` | `21400` |
| `channel_capacity` | integer (`usize`) | no | `32768` | Capacity of the internal live broadcast channel. | Values > 0 | `32768` |

### `[la-cal]`

| Key | Type | Required | Default | Description | Constraints / Valid values | Example |
|---|---|---|---|---|---|---|
| `ws_url` | string (WebSocket URL) | yes | — | LA-CAL OWP WebSocket endpoint configured for UCI ingestion and `ServiceStatus` publication. | Must parse as a valid WebSocket request URL. Only the `ws://` scheme is supported. | `"ws://127.0.0.1:21402"` |
| `service_id` | string | yes | — | OWP service identifier Graupel presents during LA-CAL INIT negotiation. | Must match the OWP identifier grammar: non-empty ASCII letters, digits, underscore, hyphen, and dot only. | `"graupel"` |
| `subscriptions` | array of objects | no | `[]` | List of LA-CAL topics to subscribe to. Each object needs `sid`, `message_name`, and `topic`. | `message_name` must be a supported UCI type. | `[{sid="s4", message_name="SystemStatus", topic="mission.system-status"}]` |
| `service_status_interval_secs` | integer (`u64`) | no | `5` | Interval in seconds between periodic UCI v2.5 `ServiceStatus` publications onto `mission.service-status`. | Values `> 0`. | `5` |

### `[health]`

| Key | Type | Required | Default | Description | Constraints / Valid values | Example |
|---|---|---|---|---|---|---|
| `enabled` | boolean | no | `true` | Enables the HTTP health/readiness/status listener. | `true` or `false`. | `true` |
| `address` | string | no | `"127.0.0.1"` | Bind address for health endpoints. Overridden by `GRAUPEL_HEALTH_ADDRESS` (`0.0.0.0` in `Containerfile`). | Must be a valid address accepted by the OS for TCP bind. | `"127.0.0.1"` |
| `port` | integer (`u16`) | yes* | — | Bind port for `/health`, `/ready`, `/status`, `/metrics`. Overridden by the `GRAUPEL_HEALTH_PORT` environment variable. <br><br>*\*Required if `health.enabled = true` and `GRAUPEL_HEALTH_PORT` is not set. If neither is provided, Graupel will fail to start.* | `0..=65535` | `21401` |

### `[registry]`

| Key | Type | Required | Default | Description | Constraints / Valid values | Example |
|---|---|---|---|---|---|---|
| `reap_timeout_secs` | integer (`u64`) | no | `30` | Entity expiry timeout. Entities with no updates for at least this duration are expired and emit a delete packet. | Must be in `1..=3600`. | `30` |

## CLI Flags

| Flag | Required | Description |
|---|---|---|
| `--config <path>` | yes | Path to TOML configuration file. |
| `--health-check` | no | Run a fast HTTP health check locally (requires the `GRAUPEL_HEALTH_PORT` environment variable). |
| `-h`, `--help` | no | Print usage and exit. |

## Environment Variables

| Variable                 | Required | Description                                                                                                                                                                  |
| ------------------------ | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `GRAUPEL_WS_ADDRESS`     | no       | Overrides `websocket.address` with a valid IPv4 bind address (`0.0.0.0` in `Containerfile`). Empty or whitespace-only values are treated as unset. |
| `GRAUPEL_HEALTH_ADDRESS` | no       | Overrides `health.address` with a valid IPv4 bind address (`0.0.0.0` in `Containerfile`). Empty or whitespace-only values are treated as unset. |
| `GRAUPEL_HEALTH_PORT`    | no (if `health.port` set) | Specifies the port for the health listener and for `--health-check`. Overrides the config file `health.port`. If neither are set, application startup will fail.             |
| `GRAUPEL_NAMESPACE_UUID` | no       | Override the fallback namespace UUID used to dynamically generate the component's runtime `SystemID`, `SubsystemID`, and `ServiceID`. Overrides the config file `identity.namespace_uuid`. Empty or whitespace-only values are treated as unset. |
| `GRAUPEL_MISSION_NAME`   | no       | Configure the mission name used to derive the active `MissionID` filter for incoming UCI messages and `MessageHeader.MissionID` on published `ServiceStatus` messages. Overrides the config file `identity.mission_name`. Empty or whitespace-only values are treated as unset. |
| `RUST_LOG`               | no       | Standard `tracing`/`EnvFilter` log filter (for example: `info`, `debug`, `graupel=debug`).                                                                                   |

## Precedence

1. `RUST_LOG` (when set)
2. Built-in default filter (`graupel=info`)

All transport/runtime settings are loaded from the TOML file passed with `--config`.

## Effective behavior notes

- Only DIS PDUs with header `exercise_id == dis.exercise_id` are processed.
- Stale expiry uses monotonic time and the boundary is inclusive (`last_seen + timeout <= now`).
- A newly connected WebSocket client receives snapshot packets before live stream updates.

## Example

```toml
[identity]
namespace_uuid = "507e1ce1-1111-4444-8888-507e1ce11111"
system_name = "supercell"
subsystem_name = "supercell.subsystem.graupel"

[dis]
multicast_addr = "239.1.2.3"
port = 21100
exercise_id = 1
# multicast_iface = "0.0.0.0"

[websocket]
address = "0.0.0.0"
port = 21400
channel_capacity = 32768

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
