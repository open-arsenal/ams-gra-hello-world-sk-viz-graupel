# Graupel CZML Bridge Contract

This document defines the implemented data contract for Graupel.

Graupel is a transparent bridge for simulation data:
- DIS `EntityState` PDUs in (UDP)
- UCI v2.5 messages into CZML via the UCI translation adapter
- Periodic UCI v2.5 `ServiceStatus` messages out onto LA-CAL topic `mission.service-status`
- CZML JSON packets out (WebSocket text frames)
- Source payloads are forwarded with minimal interpretation

---

## 1. Input Contract (DIS)

### 1.1 Identity Resolution

Graupel identifies itself on the local network (such as when connecting to LA-CAL, publishing `ServiceStatus`, or initializing runtime state) via `SystemID`, `SubsystemID`, and `ServiceID`.

These identifiers are generated at startup. Graupel explicitly supports on-the-fly `UUIDv5` generation using a namespace realm and a deterministic component name:
- **Realm UUID**: Resolved in order of precedence: `GRAUPEL_NAMESPACE_UUID` environment variable → `identity.namespace_uuid` in the config file → Hardcoded fallback `507e1ce1-1111-4444-8888-507e1ce11111`.
- **SystemID**: `UUIDv5(Realm, identity.system_name)` (where `identity.system_name` defaults to `"supercell"`).
- **SubsystemID**: `UUIDv5(Realm, identity.subsystem_name)` (where `identity.subsystem_name` defaults to `"supercell.subsystem.graupel"`).
- **ServiceID**: `UUIDv5(Realm, la-cal.service_id)` (deterministic `ServiceID` advertised in published `ServiceStatus` messages).
- **MissionID** (Filtering): If a `GRAUPEL_MISSION_NAME` environment variable (or `identity.mission_name` in config) is set, Graupel derives the active `MissionID` as `UUIDv5(Realm, mission_name)`.

Legacy/testing environments can override these dynamic IDs explicitly using `identity.system_uuid` and `identity.subsystem_uuid` in the configuration.

### 1.2 Accepted PDU type

Graupel processes only `EntityState` PDUs.

- `EntityState` → processed
- Any other PDU type → ignored with debug logging

### 1.3 Consumed DIS fields

| DIS field | Purpose in Graupel |
|---|---|
| `entity_id.simulation_address.site_id` | Entity identity key / CZML `id` suffix |
| `entity_id.simulation_address.application_id` | Entity identity key / CZML `id` suffix |
| `entity_id.entity_id` | Entity identity key / CZML `id` suffix |
| `entity_location.{x,y,z}_coordinate` | CZML `position.cartesian` (ECEF meters) |
| `entity_linear_velocity.{first,second,third}_vector_component` | CZML `properties.vx/vy/vz` |
| `dead_reckoning_parameters.linear_acceleration.{first,second,third}_vector_component` | CZML `properties.ax/ay/az` |
| `entity_orientation.{psi,theta,phi}` | CZML `properties.psi/theta/phi` |
| `dead_reckoning_parameters.angular_velocity.{first,second,third}_vector_component` | CZML `properties.dp/dq/dr_rate` |
| `dead_reckoning_parameters.algorithm` | CZML `properties.drm` (integer enum value) |
| `pdu.header.time_stamp` | CZML `properties.dis_timestamp` |
| `force_id` | CZML `properties.force_id` (normalized integer mapping) |
| `entity_type.{kind,domain,country,category,subcategory,specific,extra}` | CZML `properties.entity_type_*` |
| `entity_marking.marking_string` | CZML `properties.marking` (trimmed) |
| `entity_appearance` | CZML `properties.appearance` (raw `u32`) |

Field-width note:
- `entity_type_country` maps to DIS country code width (`u16`).
- Remaining `entity_type_*` fields map to DIS `u8`-width fields.

### 1.3 Datagram parsing

A single UDP datagram may contain one or more DIS PDUs. Graupel parses and processes all PDUs returned by `dis_rs::parse` for each datagram.

If parsing succeeds but yields zero actionable PDUs for a datagram, Graupel ignores that datagram without error and continues processing.

### 1.4 Identity and key format

Entities are tracked by DIS triplet:

```
(site_id, application_id, entity_id)
```

DIS-derived CZML string ID format:

```
"dis-<site_id>-<application_id>-<entity_id>"
```

The `dis-` prefix is part of the external CZML contract and separates DIS truth data from other entity namespaces.

---

## 2. Transformation Semantics

### 2.1 Coordinate handling

Graupel performs **no coordinate conversion**.

- Output position uses `position.cartesian: [x, y, z]`
- Values are raw DIS ECEF meters
- No `cartographicDegrees` is emitted

### 2.2 Motion/orientation handling

Graupel forwards raw DIS values directly to CZML `properties`:

- Velocity: `vx`, `vy`, `vz`
- Linear acceleration: `ax`, `ay`, `az`
- Orientation: `psi`, `theta`, `phi`
- Angular velocity: `dp`, `dq`, `dr_rate`
- Dead reckoning algorithm: `drm` as integer enum value
- Time metadata: `dis_timestamp` from the PDU header

### 2.3 Force ID mapping

Graupel normalizes `ForceId` to integer values:

| Force group | Output `force_id` |
|---|---|
| Friendly variants | `1` |
| Opposing variants | `2` |
| Neutral variants | `3` |
| Other/unknown | `0` |

---

## 3. Entity Lifecycle

### 3.1 Events

| Event | Trigger | Output |
|---|---|---|
| Added | First `EntityState` for key | Add packet |
| Updated | Subsequent `EntityState` for key | Update packet (same shape as add) |
| Expired | `last_seen + reap_timeout <= now` | Delete packet |

### 3.2 Stale expiry behavior

- Timeout configured by `registry.reap_timeout_secs` (default 30)
- Expiry sweep runs once per receive-loop iteration:
  - after datagram processing (including ignored datagrams)
  - on 1-second receive timeouts
  - after recoverable receive/parse errors
- Timestamps are monotonic (`Instant`), not wall clock

---

## 4. Output Contract (CZML over WebSocket)

Every message is a JSON array with two elements:

```json
[documentPacket, entityPacket]
```

### 4.1 Document packet (element 0)

```json
{
  "id": "document",
  "name": "graupel",
  "version": "1.0"
}
```

### 4.2 Add/Update packet (element 1)

Add and update payloads are structurally identical.

```json
{
  "id": "dis-<site>-<app>-<entity>",
  "position": {
    "cartesian": [<x>, <y>, <z>]
  },
  "properties": {
    "vx": <float>,
    "vy": <float>,
    "vz": <float>,
    "ax": <float>,
    "ay": <float>,
    "az": <float>,
    "psi": <float>,
    "theta": <float>,
    "phi": <float>,
    "dp": <float>,
    "dq": <float>,
    "dr_rate": <float>,
    "drm": <int>,
    "force_id": <int>,
    "entity_type_kind": <int>,
    "entity_type_domain": <int>,
    "entity_type_country": <int>,
    "entity_type_category": <int>,
    "entity_type_subcategory": <int>,
    "entity_type_specific": <int>,
    "entity_type_extra": <int>,
    "marking": "<string>",
    "appearance": <int>
  }
}
```

### 4.3 Delete packet (element 1)

```json
{
  "id": "dis-<site>-<app>-<entity>",
  "delete": true
}
```

Delete packets contain only `id` and `delete`.

---

## 5. UCI → CZML Translation Contract

The UCI translation adapter accepts UCI v2.5 message structures and produces CZML JSON packet values. Runtime LA-CAL receive/broadcast wiring is not part of this contract.

### 5.1 MissionID Filtering

Graupel supports multi-tenant separation using the `MissionID` header field in incoming UCI messages.
If a `GRAUPEL_MISSION_NAME` (or `identity.mission_name`) is configured, Graupel derives the expected Mission ID UUID using `UUIDv5(namespace_uuid, mission_name)`. Any incoming UCI message that does not contain this exact UUID in its `MessageHeader.MissionID.UUID` field is silently dropped. If no mission name is configured, Graupel processes all incoming messages without filtering.

### 5.2 Accepted UCI message types

The adapter supports the following subset of UCI v2.5 messages:

| UCI message | Primary UUID used for CZML `id` |
|---|---|
| `PositionReport` | `MessageData.SystemID.UUID` |
| `PositionReportDetailed` | first `MessageData.PositionReportData[*].PositionSource` UUID, falling back to `MessageHeader.SystemID.UUID` |
| `NavigationReport` | `MessageData.SystemID.UUID` |
| `SystemStatus` | `MessageData.SystemID.UUID` |
| `SubsystemStatus` | `MessageData.SubsystemID.UUID` |
| `ServiceStatus` | `MessageData.ServiceID.UUID` |
| `OperatorNotification` | `MessageData.OperatorNotificationID.UUID` |
| `ESM_Activity` | `MessageData.SubsystemID.UUID` |
| `SignalReport` | `MessageData.SignalReportID.UUID` |
| `PO_Activity` | `MessageData.SubsystemID.UUID` |
| `ObservationMeasurementReport` | `MessageData.ObservationMeasurementReportID.UUID` |

UCI-derived CZML string ID format:

```text
"uci-<UUID>"
```

### 5.2 UCI add/update packet

Every UCI add/update packet is a JSON array with two elements:

```json
[documentPacket, entityPacket]
```

Document packet shape is the same as DIS CZML output.

Entity packet shape:

```json
{
  "id": "uci-<UUID>",
  "position": {
    "cartographicDegrees": [<longitude_degrees>, <latitude_degrees>, <altitude_meters>]
  },
  "properties": {
    "source": "uci",
    "message_type": "<UCI message name>",
    "primary_uuid": "<UUID>",
    "uci": {
      "<UCI message name>": { "...": "original typed UCI message serialized as JSON" }
    }
  }
}
```

`position` is omitted when the message has no obvious absolute geospatial point. Relative/reference-frame positions are preserved inside `properties.uci` and are not resolved into coordinates by Graupel.

### 5.3 UCI coordinate handling

UCI latitude and longitude fields are radians. Cesium `cartographicDegrees` requires longitude and latitude in degrees, so Graupel converts only the angular units needed for this CZML field. Altitude is forwarded in meters.

### 5.4 UCI lifecycle handling

For UCI message types with `ObjectState`, `ObjectState: REMOVED` emits a delete packet:

```json
{
  "id": "uci-<UUID>",
  "delete": true
}
```

UCI-derived packets do not use DIS stale-timeout behavior. Without an explicit source lifecycle signal, Graupel does not infer that a UCI object should be deleted.

### 5.5 Outbound UCI `ServiceStatus` publication (LA-CAL)

In addition to subscribing to configured LA-CAL topics, Graupel runs a sibling verbose LA-CAL publisher connection that periodically publishes UCI v2.5 `ServiceStatus` messages onto `mission.service-status` every `la-cal.service_status_interval_secs` seconds (default `5`, must be `> 0`):

- **Identity**: `MessageHeader.SystemID` uses the resolved `SystemID`; `MessageHeader.ServiceID` and `MessageData.ServiceID` use the deterministic `UUIDv5(Realm, la-cal.service_id)` with `DescriptiveLabel` set to `la-cal.service_id`; `MessageHeader.MissionID` is included when a mission name is configured and omitted otherwise.
- **State**: `MessageData.ServiceState` reports `Normal` (`NORMAL`) when Graupel is ready and the LA-CAL subscriber is connected with all configured subscriptions active, and `Degraded` (`DEGRADED`) otherwise.
- **Uptime**: `MessageData.TimeUp` reports elapsed process uptime as an ISO-8601 duration (`PT<seconds>S`).

---

## 6. Health and Readiness HTTP Endpoints

### 6.1 Transport

- Protocol: HTTP over TCP
- Bind: `health.address`:`GRAUPEL_HEALTH_PORT` (address defaults to `127.0.0.1` in code / `0.0.0.0` in `Containerfile` via `GRAUPEL_HEALTH_ADDRESS`; port must be explicitly configured via `GRAUPEL_HEALTH_PORT` env var or `health.port`)

### 6.2 Endpoints

| Endpoint | Purpose | Behavior |
|---|---|---|
| `GET /health` | Liveness probe | Always returns `200` with `{"status":"ok"}` while process is running |
| `GET /ready` | Readiness probe | Returns `200` after startup completes; returns `503` during startup/shutdown |
| `GET /status` | Basic status | Returns `200` JSON with `status`, `version`, `uptime_seconds` |
| `GET /metrics` | Observability | Returns Prometheus-formatted metrics text |

## 7. WebSocket Delivery Semantics

### 7.1 Transport

- Protocol: WebSocket over TCP
- Message type: text frames
- Payload: JSON-serialized CZML arrays

### 7.2 Snapshot on connect

When a client connects:
1. Graupel sends current stateful snapshot packets (active DIS entities plus current stateful UCI facets keyed by `uci-<message_type>-<UUID>`; transient detection and alert messages such as `SignalReport`, `ObservationMeasurementReport`, and `OperatorNotification` are broadcast live only and excluded from the reconnect snapshot)
2. Graupel then streams live add/update/delete packets

Graupel subscribes each client to live broadcast delivery before fetching the snapshot to ensure no live updates are missed during snapshot transmission. Because CZML operations are idempotent by entity ID and UCI message facet, any duplicate updates received during this overlap are harmless.

Snapshot order is unspecified.

### 7.3 Broadcast behavior

- Broadcast channel fan-out to all connected clients
- Lagged clients log warnings and skip missed messages
- Per-client send failures are isolated and do not terminate the server

---

## 8. Configuration Contract

```toml
[dis]
multicast_addr = "239.1.2.3"
port = 21100
exercise_id = 1
multicast_iface = "0.0.0.0" # optional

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

Notes:
- `exercise_id` is required configuration and is enforced against each received DIS PDU header.
- `la-cal.ws_url` is required and must parse as a `ws://` WebSocket URL accepted by the LA-CAL client stack.
- `la-cal.service_id` is required and must match the OWP identifier grammar used during LA-CAL INIT negotiation.
- `la-cal.service_status_interval_secs` defaults to `5` and must be `> 0`.
- PDUs with non-matching header exercise IDs are dropped and do not affect registry or WebSocket output.

---

## 9. Explicitly Out of Contract

The following are intentionally not part of the current Graupel output contract:

- Server-side WGS84/ECEF geodetic conversion
- UCI relative/reference-frame position resolution
- UCI semantic fusion, enrichment, or nested-field summarization
- Generic timeout-based lifecycle deletion for UCI objects
- Billboard/point styling output
- String-valued dead reckoning algorithm labels
- Client rendering behavior semantics
