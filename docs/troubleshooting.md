# Troubleshooting

This guide covers common issues encountered when running or developing Graupel.

## 1. No entities appear in the visualization / No DIS traffic received

If Graupel starts successfully but does not seem to receive any DIS traffic, check the following:

- **Host Network Mode:** Multicast reception in containers requires the container to share the host's network namespace. Ensure you are running with `--network host` (or `network_mode: host` in compose).
- **Correct Interface:** Graupel binds to the wildcard address by default. If your host has multiple active network interfaces, the OS might route the multicast join to the wrong interface. Explicitly set `multicast_iface = "x.x.x.x"` in `config/graupel.toml` to the IP address of the interface receiving the DIS traffic.
- **Exercise ID Mismatch:** Graupel filters incoming DIS packets by `exercise_id`. Verify that the `exercise_id` in your `graupel.toml` matches the ID being transmitted by the DIS source (e.g., Supercell).
- **Firewall/Routing:** Ensure your firewall allows UDP traffic on the configured DIS port (default `21100`). On Linux, you can verify multicast groups with `ip maddr`.

## 2. LA-CAL WebSocket Connection Refused

If Graupel logs errors about failing to connect to the OMS LA-CAL:

- Verify that the Sleet server (or your equivalent LA-CAL endpoint) is running and accessible.
- Check the `[la-cal]` section in `graupel.toml` to ensure the `ws_url` points to the correct IP and port (e.g., `ws://127.0.0.1:21402`).
- If running in a container without host networking, `127.0.0.1` will point to the container itself, not the host where Sleet might be running.

## 3. Client WebSocket Disconnections

If web clients (like Worldview) disconnect unexpectedly:

- Check the Graupel logs for buffer overflows or client timeouts.
- Ensure no intermediary proxy or load balancer is dropping long-lived idle WebSocket connections. You may need to configure proxy timeouts.

## 4. Build Failures (Missing Sleet Dependencies)

If compiling from source fails with missing dependencies related to `sleet`:

- Graupel depends on common types from the `sleet` repository. Ensure the `sleet` repository is cloned into a `sleet/` subdirectory within the `graupel` project as expected by the workspace structure, or override the dependency paths in `Cargo.toml`.
