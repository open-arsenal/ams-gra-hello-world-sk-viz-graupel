# OMS Service Contract: Graupel

## 1. Scope

**Identification**: Graupel CZML Bridge Service

**Version**: 1.0.0

**OMS Standard Version**: v2.5

This document defines the service contract for Graupel in accordance with OMS v2.5 (`14_1_OMSC-TMP-003_RevM_ServiceContractTemplate_DandD_v2_5.docx`). Graupel serves the architectural role of an **OMS Isolator**.

## 2. Applicable Documents

- Open Mission Systems (OMS) Standard v2.5 (OMSC-STD-001)
- Universal Command and Control Interface (UCI) Standard v2.5

## 3. Service Identification

**Service Name**: Graupel CZML Bridge Isolator

**Service Vendor**: Graupel Project

**Service Class**: Isolator / Bridge

## 4. Interfaces and Boundaries

Graupel acts as an Isolator bridging the OMS Mission Package and external visualization clients/legacy DIS environments.

### 4.1. OMS-Facing Boundary

The OMS-facing boundary connects to the Mission Package Abstract Service Bus (ASB).

- **Binding**: Sleet Language-Agnostic CAL (LA-CAL) over WebSocket.
- **Data Exchange**: Subscribes to OMS Messages (UCI) formatted as JSON over the LA-CAL WebSocket protocol. See [uci-interaction-icd.md](uci-interaction-icd.md) for the complete list of subscribed messages.
- **Non-OMS Messages**: None. No non-OMS data crosses the OMS-facing boundary.

### 4.2. External Boundary

The external boundary interfaces with systems outside the Mission Package.

- **Inputs**: DIS `EntityState` PDUs over UDP Multicast.
- **Outputs**: CZML formatted packets over WebSockets to external UI clients (e.g., Worldview).

### 4.3. Lifecycle & OS Facade

Graupel complies with the OMS Critical Abstraction Layer (CAL) and OS Facade specifications for service lifecycle management.

- **Startup/Shutdown**: Managed via process lifecycle; connects to Sleet LA-CAL OWP WebSocket on startup to subscribe to configured topics.
- **Health Monitoring**: Currently exposes health and readiness probes via HTTP endpoints (`/health`, `/ready`, `/status`). Publication of `SystemStatus` via LA-CAL is [TBD].

## 5. Security & Isolation

Graupel enforces isolation between the ASB and the external viewer clients. It does not publish external data (DIS) back into the OMS Mission Package; it acts as a one-way sink for OMS Data and merges it with DIS data solely for external presentation.

## 6. Service Parameters

- `dis.multicast_addr` / `dis.port`: External DIS UDP receive endpoint.
- `dis.exercise_id`: DIS Exercise ID to filter incoming PDUs.
- `websocket.address` / `websocket.port`: External TCP bind for CZML output server.
- `la-cal.ws_url`: OMS-facing WebSocket URL for the Sleet LA-CAL OWP endpoint.
- `health.port`: HTTP health check endpoint port.
- `registry.reap_timeout_secs`: Timeout in seconds before stale DIS entities are purged.
