# UCI Interaction ICD: Graupel

## 1. Scope

**Service**: Graupel CZML Bridge Service

**UCI Standard Version**: v2.5

This Interface Control Document (ICD) defines the Universal Command and Control Interface (UCI) messages published and subscribed to by Graupel, following `06_OAC-SPC-002_RevA_UCI_NormalizedInterfaceSpecification_v2_5.docx`.

## 2. Interaction Patterns

### 2.1. Mission Data Subscriptions

**Pattern**: Data Subscription

- **Direction**: Subscribed by Graupel
- **Description**: Graupel acts as a passive consumer of numerous UCI messages to populate its internal registry and translate state into CZML properties. The exact subset is configured via `la-cal.subscriptions`.
- **Subscribed Messages** (typical config):
  - `SystemStatus`: Translates system readiness and health.
  - `SubsystemStatus`: Translates subsystem state and modes.
  - `ServiceStatus`: Translates software service state.
  - `PositionReport` & `PositionReportDetailed`: Translates entity kinematics (location, orientation).
  - `NavigationReport`: Translates active navigation mode.
  - `ObservationMeasurementReport`: Translates line-of-sight and sensor observations.
  - `OperatorNotification`: Translates alerts for display.
  - `SignalReport`, `ESM_Activity`, `PO_Activity`: Translates specialized payload/sensor states.

### 2.2. System Status Reporting (TBD)

**Pattern**: Status Reporting (Periodic)

- **Message**: `SystemStatus`
- **Direction**: Published by Graupel
- **Frequency**: [TBD]
- **Description**: Graupel currently exposes HTTP readiness/liveness endpoints but must implement LA-CAL `SystemStatus` publication to achieve full Tier 1 OMS Service MPU compliance.
