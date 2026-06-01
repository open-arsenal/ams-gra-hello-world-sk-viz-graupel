#!/usr/bin/env bash
# verify-stale-delete.sh — end-to-end verification for live CZML shape + stale delete.
#
# Usage:
#   ./scripts/verify-stale-delete.sh
#
# Env vars (optional):
#   SUPERCELL_IMAGE   — default: localhost/supercell:latest
#   GRAUPEL_IMAGE     — default: localhost/graupel:latest
#   SUPERCELL_EXAMPLES — optional explicit path to supercell examples dir
#
# Exits 0 on success, 1 on failure.
set -euo pipefail

CONTAINER_RT="$(command -v podman 2>/dev/null || command -v docker 2>/dev/null || true)"
if [[ -z "${CONTAINER_RT}" ]]; then
    echo "[verify-stale-delete] ERROR: neither podman nor docker was found in PATH"
    exit 1
fi

SUPERCELL_IMAGE="${SUPERCELL_IMAGE:-localhost/supercell:latest}"
GRAUPEL_IMAGE="${GRAUPEL_IMAGE:-localhost/graupel:latest}"

SC_NAME="supercell-stale"
GR_NAME="graupel-stale"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
SUPERCELL_EXAMPLES="${SUPERCELL_EXAMPLES:-$(realpath "${REPO_DIR}/../supercell/examples" 2>/dev/null || true)}"

cleanup() {
    echo "[verify-stale-delete] cleaning up containers..."
    "${CONTAINER_RT}" rm -f "$SC_NAME" "$GR_NAME" 2>/dev/null || true
}
trap cleanup EXIT

"${CONTAINER_RT}" rm -f "$SC_NAME" "$GR_NAME" 2>/dev/null || true

if [[ -z "${SUPERCELL_EXAMPLES}" || ! -d "${SUPERCELL_EXAMPLES}" ]]; then
    echo "[verify-stale-delete] ERROR: supercell examples dir not found."
    echo "  Set SUPERCELL_EXAMPLES=/path/to/supercell/examples"
    exit 1
fi

if ! python3 -c "import websockets" 2>/dev/null; then
    echo "[verify-stale-delete] ERROR: python3 + websockets is required."
    echo "  Install: pip3 install websockets"
    exit 1
fi

echo "[verify-stale-delete] starting Supercell (${SUPERCELL_IMAGE})..."
"${CONTAINER_RT}" run -d \
    --name "$SC_NAME" \
    --network host \
    -v "${SUPERCELL_EXAMPLES}:/config:ro" \
    "$SUPERCELL_IMAGE" \
    --config /config/loopback.toml

echo "[verify-stale-delete] starting Graupel (${GRAUPEL_IMAGE})..."
"${CONTAINER_RT}" run -d \
    --name "$GR_NAME" \
    --network host \
    -v "${REPO_DIR}/config:/config:ro" \
    "$GRAUPEL_IMAGE" \
    --config /config/loopback.toml

echo "[verify-stale-delete] waiting 3s for startup..."
sleep 3

echo ""
echo "[verify-stale-delete] Assertion 1: capturing live CZML packets from ws://localhost:21400..."

CAPTURE_LIVE=$(python3 - <<'PYEOF' 2>&1 || true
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

echo "[verify-stale-delete] live CZML captured (first 500 chars):"
echo "$CAPTURE_LIVE" | head -c 500
echo ""

FAILED=0

if echo "$CAPTURE_LIVE" | grep -q '"cartesian"'; then
    echo "[verify-stale-delete] ✅ PASS: found 'cartesian' in live WS output"
else
    echo "[verify-stale-delete] ❌ FAIL: 'cartesian' not found in live WS output"
    FAILED=1
fi

if echo "$CAPTURE_LIVE" | grep -q '"vx"'; then
    echo "[verify-stale-delete] ✅ PASS: found 'vx' in live WS output"
else
    echo "[verify-stale-delete] ❌ FAIL: 'vx' not found in live WS output"
    FAILED=1
fi

if echo "$CAPTURE_LIVE" | grep -q '"drm"'; then
    echo "[verify-stale-delete] ✅ PASS: found 'drm' in live WS output"
else
    echo "[verify-stale-delete] ❌ FAIL: 'drm' not found in live WS output"
    FAILED=1
fi

if echo "$CAPTURE_LIVE" | grep -q '"cartographicDegrees"'; then
    echo "[verify-stale-delete] ❌ FAIL: found unexpected 'cartographicDegrees' in live WS output"
    FAILED=1
else
    echo "[verify-stale-delete] ✅ PASS: 'cartographicDegrees' not present"
fi

if echo "$CAPTURE_LIVE" | grep -q '"billboard"'; then
    echo "[verify-stale-delete] ❌ FAIL: found unexpected 'billboard' in live WS output"
    FAILED=1
else
    echo "[verify-stale-delete] ✅ PASS: 'billboard' not present"
fi

echo ""
echo "[verify-stale-delete] Assertion 2: stopping Supercell and checking for stale delete packet..."

CAPTURE_DELETE=$(SC_NAME="$SC_NAME" CONTAINER_RT="$CONTAINER_RT" python3 - <<'PYEOF' 2>&1 || true
import asyncio
import os
import sys
import time

async def capture():
    try:
        from websockets.asyncio.client import connect
    except ImportError:
        import websockets
        connect = websockets.connect

    sc_name = os.environ.get("SC_NAME", "supercell-stale")
    container_rt = os.environ.get("CONTAINER_RT")
    if not container_rt:
        print("ERROR: CONTAINER_RT was not provided", file=sys.stderr)
        sys.exit(1)
    uri = "ws://localhost:21400"
    deadline = time.monotonic() + 20

    try:
        async with connect(uri, open_timeout=5, ping_interval=None) as ws:
            proc = await asyncio.create_subprocess_exec(
                container_rt, "stop", sc_name,
                stdout=asyncio.subprocess.DEVNULL,
                stderr=asyncio.subprocess.DEVNULL,
            )
            print("[capture] supercell stop issued; waiting for delete packet", file=sys.stderr)

            while time.monotonic() < deadline:
                remaining = deadline - time.monotonic()
                try:
                    msg = await asyncio.wait_for(ws.recv(), timeout=min(1, remaining))
                    print(msg, flush=True)
                    if '"delete"' in msg and 'true' in msg:
                        break
                except asyncio.TimeoutError:
                    pass

            await proc.wait()
    except Exception as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        sys.exit(1)

asyncio.run(capture())
PYEOF
)

echo "[verify-stale-delete] post-stop WS output (first 500 chars):"
echo "$CAPTURE_DELETE" | head -c 500
echo ""

if echo "$CAPTURE_DELETE" | grep -qE '"delete"\s*:\s*true'; then
    echo "[verify-stale-delete] ✅ PASS: found delete packet after Supercell stopped"
else
    echo "[verify-stale-delete] ❌ FAIL: no delete packet found after Supercell stopped"
    FAILED=1
fi

echo ""
echo "[verify-stale-delete] Graupel logs (last 30 lines):"
"${CONTAINER_RT}" logs "$GR_NAME" 2>&1 | tail -30

if [ "$FAILED" -eq 0 ]; then
    echo "[verify-stale-delete] ✅ All assertions passed — live CZML + stale delete verified!"
    exit 0
else
    echo "[verify-stale-delete] ❌ Some assertions failed. See output above."
    exit 1
fi
