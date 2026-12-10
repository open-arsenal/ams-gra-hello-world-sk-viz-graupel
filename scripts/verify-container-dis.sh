#!/usr/bin/env bash
# verify-container-dis.sh — End-to-end container smoke test for Graupel.
#
# Builds the Graupel container image, starts Supercell and Graupel containers
# with --network host, waits for parsed EntityStatePdu log lines from Graupel,
# and reports PASS/FAIL.
#
# Usage:
#   bash scripts/verify-container-dis.sh [SUPERCELL_IMAGE] [SUPERCELL_CONFIG]
#
# Arguments:
#   SUPERCELL_IMAGE   Supercell image name:tag (default: localhost/supercell:latest)
#   SUPERCELL_CONFIG  Optional host path to a Supercell TOML config file.
#                     When omitted, uses /config/default.toml baked into SUPERCELL_IMAGE.
#
# Prerequisites:
#   - Podman or Docker available in PATH.
#   - A Supercell image (default: localhost/supercell:latest) must exist locally.
#   - Graupel config directory at ./config (for graupel.toml)
#
# Observability:
#   - Graupel logs are captured and checked for `entity_id` to confirm at least
#     one EntityStatePdu was received and parsed.
#   - Set RUST_LOG=debug to see all PDU types including non-EntityState.
#   - On failure, raw Graupel logs are printed to stderr for diagnosis.

set -euo pipefail

CONTAINER_RT="$(command -v podman 2>/dev/null || command -v docker 2>/dev/null || true)"
if [[ -z "${CONTAINER_RT}" ]]; then
    echo "ERROR: neither podman nor docker was found in PATH" >&2
    exit 1
fi

SUPERCELL_IMAGE="${1:-localhost/supercell:latest}"
SUPERCELL_CONFIG="${2:-${SUPERCELL_CONFIG:-}}"
GRAUPEL_IMAGE="${GRAUPEL_IMAGE:-localhost/graupel:latest}"
SUPERCELL_CONTAINER="supercell-test"
GRAUPEL_CONTAINER="graupel-test"

# Resolve paths
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
GRAUPEL_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"

cleanup() {
    echo "--- cleanup ---"
    "${CONTAINER_RT}" stop "${SUPERCELL_CONTAINER}" 2>/dev/null || true
    "${CONTAINER_RT}" stop "${GRAUPEL_CONTAINER}" 2>/dev/null || true
    "${CONTAINER_RT}" rm -f "${SUPERCELL_CONTAINER}" 2>/dev/null || true
    "${CONTAINER_RT}" rm -f "${GRAUPEL_CONTAINER}" 2>/dev/null || true
}
trap cleanup EXIT

# ── Step 1: Check prerequisites ───────────────────────────────────────────────
echo "==> Checking prerequisites..."
echo "    Container runtime: ${CONTAINER_RT}"

if ! "${CONTAINER_RT}" image inspect "${SUPERCELL_IMAGE}" >/dev/null 2>&1; then
    echo ""
    echo "ERROR: Supercell image '${SUPERCELL_IMAGE}' not found."
    echo ""
    echo "Pass an available Supercell image tag as the first argument:"
    echo "  bash scripts/verify-container-dis.sh <supercell-image> [supercell-config.toml]"
    echo ""
    exit 1
fi

SUPERCELL_RUN_ARGS=(--config /config/default.toml)
SUPERCELL_MOUNT_ARGS=()
if [[ -n "${SUPERCELL_CONFIG}" ]]; then
    if [[ ! -f "${SUPERCELL_CONFIG}" ]]; then
        echo "ERROR: Supercell config file not found at: ${SUPERCELL_CONFIG}" >&2
        exit 1
    fi
    SUPERCELL_MOUNT_ARGS=(-v "${SUPERCELL_CONFIG}:/config/supercell.toml:ro")
    SUPERCELL_RUN_ARGS=(--config /config/supercell.toml)
fi

echo "    Supercell image : ${SUPERCELL_IMAGE}"
echo "    Supercell config: ${SUPERCELL_CONFIG:-/config/default.toml (baked-in)}"
echo "    Graupel config  : ${GRAUPEL_DIR}/config/graupel.toml"

# ── Step 2: Build Graupel image ───────────────────────────────────────────────
echo ""
echo "==> Building Graupel container image (${GRAUPEL_IMAGE})..."
"${CONTAINER_RT}" build -f "${GRAUPEL_DIR}/Containerfile" -t "${GRAUPEL_IMAGE}" "${GRAUPEL_DIR}"
echo "    Build succeeded."

# ── Step 3: Start Supercell ───────────────────────────────────────────────────
echo ""
echo "==> Starting Supercell (${SUPERCELL_IMAGE})..."
"${CONTAINER_RT}" run -d --rm \
    --name "${SUPERCELL_CONTAINER}" \
    --network host \
    "${SUPERCELL_MOUNT_ARGS[@]}" \
    "${SUPERCELL_IMAGE}" \
    "${SUPERCELL_RUN_ARGS[@]}"

echo "    Supercell container started. Waiting 2s for it to begin publishing..."
sleep 2

# ── Step 4: Start Graupel ─────────────────────────────────────────────────────
echo ""
echo "==> Starting Graupel (${GRAUPEL_IMAGE}) with graupel.toml..."
"${CONTAINER_RT}" run -d --rm \
    --name "${GRAUPEL_CONTAINER}" \
    --network host \
    -e RUST_LOG=info \
    -v "${GRAUPEL_DIR}/config:/config:ro" \
    "${GRAUPEL_IMAGE}" \
    --config /config/graupel.toml

echo "    Graupel container started. Waiting 5s for PDU reception..."
sleep 5

# ── Step 5: Capture and verify logs ──────────────────────────────────────────
echo ""
echo "==> Capturing Graupel logs..."
LOGS="$("${CONTAINER_RT}" logs "${GRAUPEL_CONTAINER}" 2>&1)"

echo "--- Graupel log output ---"
echo "${LOGS}"
echo "--- end of log output ---"
echo ""

# Check for evidence of parsed EntityStatePdu (entity_id field in structured log)
if echo "${LOGS}" | grep -q "entity_id"; then
    echo "RESULT: PASS — Graupel received and parsed EntityStatePdu messages."
    echo "        (entity_id field found in log output)"
    EXIT_CODE=0
else
    echo "RESULT: FAIL — No parsed EntityStatePdu lines found in Graupel logs."
    echo ""
    echo "Diagnosis hints:"
    echo "  - Check that Supercell is actually running: ${CONTAINER_RT} logs ${SUPERCELL_CONTAINER}"
    echo "  - Check that both containers are using --network host"
    echo "  - Check multicast addresses match: graupel.toml and container.toml both use 239.1.2.3:21100"
    echo "  - Try running with RUST_LOG=debug to see all PDU types"
    EXIT_CODE=1
fi

exit "${EXIT_CODE}"
