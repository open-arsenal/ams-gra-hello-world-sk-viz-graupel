#!/usr/bin/env bash
# verify-czml-shape.sh — end-to-end verification for live CZML shape.
#
# Usage:
#   ./scripts/verify-czml-shape.sh
#
# Env vars (optional):
#   SUPERCELL_IMAGE    — default: localhost/supercell:latest
#   GRAUPEL_IMAGE      — default: localhost/graupel:latest
#   SUPERCELL_EXAMPLES — path to supercell examples dir (default: ../supercell/examples relative to repo)
#
# Exits 0 on success, 1 on failure.
set -euo pipefail

CONTAINER_RT="$(command -v podman 2>/dev/null || command -v docker 2>/dev/null || true)"
if [[ -z "${CONTAINER_RT}" ]]; then
    echo "[verify-czml-shape] ERROR: neither podman nor docker was found in PATH"
    exit 1
fi

SUPERCELL_IMAGE="${SUPERCELL_IMAGE:-localhost/supercell:latest}"
GRAUPEL_IMAGE="${GRAUPEL_IMAGE:-localhost/graupel:latest}"

SC_NAME="supercell-czml"
GR_NAME="graupel-czml"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
SUPERCELL_EXAMPLES="${SUPERCELL_EXAMPLES:-$(realpath "${REPO_DIR}/../supercell/examples" 2>/dev/null || true)}"

cleanup() {
    echo "[verify-czml-shape] cleaning up containers..."
    "${CONTAINER_RT}" rm -f "$SC_NAME" "$GR_NAME" 2>/dev/null || true
}
trap cleanup EXIT

"${CONTAINER_RT}" rm -f "$SC_NAME" "$GR_NAME" 2>/dev/null || true

if [[ -z "${SUPERCELL_EXAMPLES}" || ! -d "${SUPERCELL_EXAMPLES}" ]]; then
    echo "[verify-czml-shape] ERROR: supercell examples dir not found."
    echo "  Set SUPERCELL_EXAMPLES=/path/to/supercell/examples"
    exit 1
fi

echo "[verify-czml-shape] starting Supercell (${SUPERCELL_IMAGE})..."
"${CONTAINER_RT}" run -d \
    --name "$SC_NAME" \
    --network host \
    -v "${SUPERCELL_EXAMPLES}:/config:ro" \
    "$SUPERCELL_IMAGE" \
    --config /config/loopback.toml

echo "[verify-czml-shape] starting Graupel (${GRAUPEL_IMAGE})..."
"${CONTAINER_RT}" run -d \
    --name "$GR_NAME" \
    --network host \
    -v "${REPO_DIR}/config:/config:ro" \
    "$GRAUPEL_IMAGE" \
    --config /config/loopback.toml

echo "[verify-czml-shape] waiting 3s for startup..."
sleep 3

echo "[verify-czml-shape] connecting to ws://localhost:21400 to capture CZML packets..."
CAPTURED=""

if command -v wscat >/dev/null 2>&1; then
    CAPTURED=$(timeout 10 wscat --connect ws://localhost:21400 --no-color 2>&1 | head -20 || true)
elif python3 -c "import websockets" 2>/dev/null; then
    CAPTURED=$(timeout 15 python3 - <<'PYEOF' 2>&1 || true
import asyncio
import sys

async def capture():
    try:
        from websockets.asyncio.client import connect
    except ImportError:
        import websockets
        connect = websockets.connect

    uri = "ws://localhost:21400"
    try:
        async with connect(uri, open_timeout=5, ping_interval=None) as ws:
            for _ in range(5):
                try:
                    msg = await asyncio.wait_for(ws.recv(), timeout=5)
                    print(msg, flush=True)
                except asyncio.TimeoutError:
                    print("TIMEOUT waiting for message", file=sys.stderr)
                    break
    except Exception as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        sys.exit(1)

asyncio.run(capture())
PYEOF
)
else
    echo "[verify-czml-shape] ERROR: neither wscat nor python3+websockets available."
    exit 1
fi

echo "[verify-czml-shape] captured output (first 500 chars):"
echo "$CAPTURED" | head -c 500
echo ""

echo ""
echo "[verify-czml-shape] Graupel logs (last 20 lines):"
"${CONTAINER_RT}" logs "$GR_NAME" 2>&1 | tail -20

FAILED=0

if echo "$CAPTURED" | grep -q '"cartesian"'; then
    echo "[verify-czml-shape] ✅ PASS: found 'cartesian' in WS output"
else
    echo "[verify-czml-shape] ❌ FAIL: 'cartesian' not found in WS output"
    FAILED=1
fi

if echo "$CAPTURED" | grep -q '"vx"'; then
    echo "[verify-czml-shape] ✅ PASS: found 'vx' in WS output"
else
    echo "[verify-czml-shape] ❌ FAIL: 'vx' not found in WS output"
    FAILED=1
fi

if echo "$CAPTURED" | grep -q '"drm"'; then
    echo "[verify-czml-shape] ✅ PASS: found 'drm' in WS output"
else
    echo "[verify-czml-shape] ❌ FAIL: 'drm' not found in WS output"
    FAILED=1
fi

if echo "$CAPTURED" | grep -q '"cartographicDegrees"'; then
    echo "[verify-czml-shape] ❌ FAIL: found unexpected 'cartographicDegrees' in WS output"
    FAILED=1
else
    echo "[verify-czml-shape] ✅ PASS: 'cartographicDegrees' not present"
fi

if echo "$CAPTURED" | grep -q '"billboard"'; then
    echo "[verify-czml-shape] ❌ FAIL: found unexpected 'billboard' in WS output"
    FAILED=1
else
    echo "[verify-czml-shape] ✅ PASS: 'billboard' not present"
fi

if [ "$FAILED" -eq 0 ]; then
    echo ""
    echo "[verify-czml-shape] ✅ All assertions passed — live CZML shape verified!"
    exit 0
else
    echo ""
    echo "[verify-czml-shape] ❌ Some assertions failed."
    exit 1
fi
