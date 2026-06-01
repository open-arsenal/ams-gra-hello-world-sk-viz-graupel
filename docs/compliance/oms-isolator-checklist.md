# OMS Isolator Checklist: Graupel

## Overview

This checklist documents the compliance of the Graupel service acting as an OMS Isolator against the OMS v2.5 standard, following `19_1_OMSC-CHK-006_RevM_IsolatorChecklist_DandD_v2_5.xlsx`.

## Isolator Details

**Isolator Name**: Graupel CZML Bridge Service

**Version**: 1.0.0

**Target OMS Tier**: Tier 3 (Full Interoperability)

## Checklist Items

| Req ID  | Requirement Description                                                                                  | Compliance (Yes/No/NA) | Justification / Evidence                                                                                                                 |
| ------- | -------------------------------------------------------------------------------------------------------- | ---------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| ISO-001 | Does the Isolator have a delivered Service Contract that complies with OMSC-TMP-003?                     | Yes                    | See `oms-service-contract.md`.                                                                                                           |
| ISO-002 | Are all OMS Messages crossing the OMS-facing boundary documented?                                        | Yes                    | Documented in `oms-service-contract.md` and `uci-interaction-icd.md`.                                                                    |
| ISO-003 | Are all Non-OMS Messages crossing the OMS-facing boundary documented with rationale?                     | Yes                    | There are no Non-OMS messages crossing the **OMS-facing** boundary. Non-OMS data (DIS, CZML) strictly crosses the **External** boundary. |
| ISO-004 | Are all OMS Data Transfers crossing the OMS-facing boundary documented?                                  | Yes                    | Addressed in `oms-service-contract.md`.                                                                                                  |
| ISO-005 | Are all Non-OMS Data Transfers crossing the OMS-facing boundary documented with rationale?               | Yes                    | No Non-OMS Data Transfers cross the OMS-facing boundary.                                                                                 |
| ISO-006 | Have all OMS Messages used by the Isolator passed through a CAL between the Isolator and a test harness? | Yes                    | Assessed via LA-CAL unit and integration tests mimicking the CAL boundary.                                                               |
| ISO-007 | Do data transfers align with permitted Formats, APIs, and Protocols for the target Tier?                 | Yes                    | Uses LA-CAL (WebSocket/JSON) on the OMS boundary.                                                                                        |

## Assessment Summary

**Status**: Self-Assessed

**Assessor**: Graupel Maintainers

**Date**: (Current build)
