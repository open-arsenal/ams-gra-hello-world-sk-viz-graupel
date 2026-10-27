#!/usr/bin/env python3
"""End-to-end verification for live CZML shape and optional stale entity deletion."""

from __future__ import annotations

import argparse
import asyncio
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

WS_URI = "ws://localhost:21400"
REQUIRED_KEYS = ('"cartesian"', '"vx"', '"drm"')
FORBIDDEN_KEYS = ('"cartographicDegrees"', '"billboard"')


def find_container_runtime() -> str | None:
    """Return podman or docker executable path if available."""

    return shutil.which("podman") or shutil.which("docker")


def run_cmd(cmd: list[str], *, check: bool = True) -> subprocess.CompletedProcess[str]:
    """Run a container command and optionally raise on non-zero exit."""

    return subprocess.run(cmd, text=True, capture_output=True, check=check)


def get_ws_connect():
    """Import and return the websockets async connect callable."""

    try:
        from websockets.asyncio.client import connect

        return connect
    except ImportError:
        import websockets  # type: ignore[import-not-found]

        return websockets.connect


async def capture_live_messages(connect, count: int = 5) -> str:
    """Capture up to `count` WebSocket frames from Graupel."""

    lines: list[str] = []
    async with connect(WS_URI, open_timeout=5, ping_interval=None) as ws:
        for _ in range(count):
            try:
                msg = await asyncio.wait_for(ws.recv(), timeout=5)
                lines.append(str(msg))
            except asyncio.TimeoutError:
                lines.append("TIMEOUT waiting for message")
                break
    return "\n".join(lines)


async def capture_delete_after_stop(connect, runtime: str, sc_name: str) -> str:
    """Stop the Supercell container while listening for a stale delete CZML packet."""

    lines: list[str] = []
    deadline = time.monotonic() + 20.0
    async with connect(WS_URI, open_timeout=5, ping_interval=None) as ws:
        proc = await asyncio.create_subprocess_exec(
            runtime,
            "stop",
            sc_name,
            stdout=asyncio.subprocess.DEVNULL,
            stderr=asyncio.subprocess.DEVNULL,
        )
        while time.monotonic() < deadline:
            remaining = deadline - time.monotonic()
            try:
                msg = str(await asyncio.wait_for(ws.recv(), timeout=min(1.0, max(0.1, remaining))))
                lines.append(msg)
                if '"delete"' in msg and "true" in msg:
                    break
            except asyncio.TimeoutError:
                pass
        await proc.wait()
    return "\n".join(lines)


def check_live_shape(prefix: str, captured: str) -> bool:
    """Validate required and forbidden CZML keys in captured WebSocket output."""

    failed = False
    for key in REQUIRED_KEYS:
        name = key.strip('"')
        if key in captured:
            print(f"[{prefix}] PASS: found '{name}' in WS output")
        else:
            print(f"[{prefix}] FAIL: '{name}' not found in WS output")
            failed = True
    for key in FORBIDDEN_KEYS:
        name = key.strip('"')
        if key in captured:
            print(f"[{prefix}] FAIL: found unexpected '{name}' in WS output")
            failed = True
        else:
            print(f"[{prefix}] PASS: '{name}' not present")
    return not failed


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--stale-delete",
        action="store_true",
        help="Also stop Supercell and verify stale entity delete packet emission",
    )
    args = parser.parse_args()

    prefix = "verify-stale-delete" if args.stale_delete else "verify-czml-shape"
    suffix = "stale" if args.stale_delete else "czml"
    sc_name = f"supercell-{suffix}"
    gr_name = f"graupel-{suffix}"

    runtime = find_container_runtime()
    if not runtime:
        print(f"[{prefix}] ERROR: neither podman nor docker was found in PATH")
        return 1

    repo_dir = Path(__file__).resolve().parent.parent
    default_examples = (repo_dir.parent / "supercell" / "examples").resolve()
    supercell_examples = Path(os.environ.get("SUPERCELL_EXAMPLES", str(default_examples)))
    supercell_image = os.environ.get("SUPERCELL_IMAGE", "localhost/supercell:latest")
    graupel_image = os.environ.get("GRAUPEL_IMAGE", "localhost/graupel:latest")

    if not supercell_examples.is_dir():
        print(f"[{prefix}] ERROR: supercell examples dir not found.")
        print("  Set SUPERCELL_EXAMPLES=/path/to/supercell/examples")
        return 1

    try:
        connect = get_ws_connect()
    except ImportError:
        connect = None
        if args.stale_delete or not shutil.which("wscat"):
            print(f"[{prefix}] ERROR: python3 + websockets is required.")
            return 1

    run_cmd([runtime, "rm", "-f", sc_name, gr_name], check=False)
    try:
        print(f"[{prefix}] starting Supercell ({supercell_image})...")
        run_cmd(
            [
                runtime,
                "run",
                "-d",
                "--name",
                sc_name,
                "--network",
                "host",
                "-v",
                f"{supercell_examples}:/config:ro",
                supercell_image,
                "--config",
                "/config/loopback.toml",
            ]
        )

        print(f"[{prefix}] starting Graupel ({graupel_image})...")
        run_cmd(
            [
                runtime,
                "run",
                "-d",
                "--name",
                gr_name,
                "--network",
                "host",
                "-v",
                f"{repo_dir / 'config'}:/config:ro",
                graupel_image,
                "--config",
                "/config/loopback.toml",
            ]
        )

        print(f"[{prefix}] waiting 3s for startup...")
        time.sleep(3)

        print(f"[{prefix}] connecting to {WS_URI} to capture CZML packets...")
        if connect is not None:
            try:
                captured = asyncio.run(capture_live_messages(connect))
            except Exception as exc:  # noqa: BLE001
                captured = f"ERROR: {exc}"
        else:
            proc = run_cmd(["timeout", "10", "wscat", "--connect", WS_URI, "--no-color"], check=False)
            captured = "\n".join((proc.stdout + proc.stderr).splitlines()[:20])

        print(f"[{prefix}] captured output (first 500 chars):\n{captured[:500]}\n")
        passed = check_live_shape(prefix, captured)

        if args.stale_delete and connect is not None:
            print(f"\n[{prefix}] stopping Supercell and checking for stale delete packet...")
            try:
                captured_delete = asyncio.run(capture_delete_after_stop(connect, runtime, sc_name))
            except Exception as exc:  # noqa: BLE001
                captured_delete = f"ERROR: {exc}"
            print(f"[{prefix}] post-stop WS output (first 500 chars):\n{captured_delete[:500]}\n")
            if re.search(r'"delete"\s*:\s*true', captured_delete):
                print(f"[{prefix}] PASS: found delete packet after Supercell stopped")
            else:
                print(f"[{prefix}] FAIL: no delete packet found after Supercell stopped")
                passed = False

        logs = run_cmd([runtime, "logs", gr_name], check=False)
        log_tail = "\n".join((logs.stdout + logs.stderr).splitlines()[-25:])
        print(f"\n[{prefix}] Graupel logs:\n{log_tail}")
        return 0 if passed else 1
    finally:
        print(f"[{prefix}] cleaning up containers...")
        run_cmd([runtime, "rm", "-f", sc_name, gr_name], check=False)


if __name__ == "__main__":
    raise SystemExit(main())
