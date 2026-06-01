# OMS Service Contract Addendum: Graupel

## 1. Scope

**Service**: Graupel CZML Bridge Service

**GRA Version**: [TBD]

**OMS Standard**: v2.5

This document serves as the OMS Service Contract Addendum for the Graupel service, mapping AMS GRA requirements to the OMS implementation details as required by GRA-MPU-002.

## 2. Service Description

Graupel provides visualization bridging capabilities (transforming DIS and UCI into CZML) within the AMS mission system architecture. It operates as an AMS GRA compatible **OMS Service MPU** providing **OMS Isolator functionality**.

## 3. AMS GRA Interfaces & Openness

- **Transport (OMS-Facing)**: Graupel utilizes the Abstract Service Bus (ASB) provided by the hosting platform, accessed via the OMS Critical Abstraction Layer (CAL). This interface is **Open**.
- **Message Exchange Layer (MEL)**: N/A - Graupel does not have a MEL interface.
- **Transport (External)**:
  - **DIS Interface**: Standard DIS protocol over UDP. This interface is **Open**.
  - **WebSocket Interface**: Open standard WebSocket endpoint for client access. This interface is **Open**.

## 4. OMS Addendum

### 4.1. CAL Binding

Graupel utilizes the Sleet Language-Agnostic CAL (LA-CAL) binding over a WebSocket OWP connection (`la-cal.ws_url`) for all ASB interactions on the OMS-facing boundary.

### 4.2. Isolator Functionality

Per AMS GRA guidelines, Graupel physically and logically isolates the Mission System from external UI clients and legacy DIS networks. It performs message format conversion (UCI/DIS to CZML) and protocol conversion (LA-CAL/UDP to Client WebSockets) while enforcing one-way data flow out of the ASB.

### 4.3. Data Exchange Constraints

- Delivery reliability: Handled by the underlying TCP/WebSocket layer for LA-CAL communication and output WebSocket clients; UDP for external DIS ingest (best-effort delivery).

## 5. Security Addendum

### 5.1. Controls & Risks

- **Compute Constraints**: Memory usage scales with the number of tracked entities in the internal snapshot registry.
- **Security Constraints**: As a read-only bridge (from the perspective of the ASB), Graupel exposes state externally via WebSockets. Network segmentation must ensure only authorized clients can access the external WebSocket port.
- **Supply Chain Risks**: Graupel relies on standard Rust crates mapped in `Cargo.lock`. Supply chain analysis is performed via `cargo deny`.

### 5.2. Application Security Testing

- **Static Application Security Analysis (SAST)**: Enforced via `cargo clippy`, `cargo audit`, and `cargo deny` during the CI pipeline.
- **Dynamic Application Security Testing (DAST)**: Assessed via end-to-end launch tests and network interface verification.
