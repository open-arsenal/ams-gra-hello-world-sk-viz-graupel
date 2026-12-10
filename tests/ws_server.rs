//! Async integration tests for the WebSocket broadcast server.
//!
//! All tests bind to `127.0.0.1:0` so the OS assigns a free port, then
//! extract the actual bound port from the `TcpListener` before handing it to
//! `WsServer::run`.

use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{client_async, connect_async};

use graupel::ws_server::WsServer;

/// Helper: bind a loopback listener on OS-assigned port and return it with its address.
fn bind_loopback() -> (TcpListener, std::net::SocketAddr) {
    let addr: std::net::SocketAddr = "127.0.0.1:0".parse().unwrap();
    let socket = tokio::net::TcpSocket::new_v4().expect("new_v4");
    socket.set_reuseaddr(true).expect("set_reuseaddr");
    socket.bind(addr).expect("bind loopback");
    let listener = socket.listen(1024).expect("listen loopback");
    let bound_addr = listener.local_addr().expect("local_addr");
    (listener, bound_addr)
}

/// Helper: connect a WS client to `ws://addr`.
async fn connect_ws(
    addr: std::net::SocketAddr,
) -> tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>> {
    let url = format!("ws://{addr}");
    let (ws, _resp) = connect_async(&url).await.expect("ws connect");
    ws
}

/// Wait until a broadcast sender reaches `expected` receiver count.
async fn wait_for_receiver_count(
    tx: &tokio::sync::broadcast::Sender<String>,
    expected: usize,
    timeout: Duration,
) {
    let start = Instant::now();
    loop {
        if tx.receiver_count() == expected {
            return;
        }

        assert!(
            start.elapsed() < timeout,
            "timed out waiting for receiver_count={expected}; current={}",
            tx.receiver_count()
        );

        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

// ── Test 1: single client receives a broadcast message ───────────────────────

#[tokio::test]
async fn test_single_client_receives_broadcast() {
    let server = WsServer::new(16);
    let tx = server.broadcast_tx();

    let (listener, addr) = bind_loopback();
    tokio::spawn(server.run(listener));

    // Give the server a moment to start accepting.
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = connect_ws(addr).await;

    // Send a broadcast message.
    let msg = r#"{"test":"broadcast"}"#.to_string();
    tx.send(msg.clone()).expect("send broadcast");

    // Client should receive it.
    let frame = client
        .next()
        .await
        .expect("expected frame")
        .expect("frame ok");
    match frame {
        Message::Text(text) => assert_eq!(text.as_str(), msg),
        other => panic!("unexpected frame type: {other:?}"),
    }
}

// ── Test 2: two clients both receive the same broadcast message ───────────────

#[tokio::test]
async fn test_two_clients_both_receive_broadcast() {
    let server = WsServer::new(16);
    let tx = server.broadcast_tx();

    let (listener, addr) = bind_loopback();
    tokio::spawn(server.run(listener));

    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client_a = connect_ws(addr).await;
    let mut client_b = connect_ws(addr).await;

    // Allow both clients to complete their handshakes and snapshot delivery.
    tokio::time::sleep(Duration::from_millis(50)).await;

    let msg = r#"{"test":"multi"}"#.to_string();
    tx.send(msg.clone()).expect("send broadcast");

    let frame_a = client_a
        .next()
        .await
        .expect("a: expected frame")
        .expect("a: frame ok");
    let frame_b = client_b
        .next()
        .await
        .expect("b: expected frame")
        .expect("b: frame ok");

    match frame_a {
        Message::Text(t) => assert_eq!(t.as_str(), msg),
        other => panic!("client_a unexpected frame: {other:?}"),
    }
    match frame_b {
        Message::Text(t) => assert_eq!(t.as_str(), msg),
        other => panic!("client_b unexpected frame: {other:?}"),
    }
}

// ── Test 3: snapshot packets arrive before live broadcast messages ────────────

#[tokio::test]
async fn test_snapshot_sent_on_connect() {
    let server = WsServer::new(16);
    let tx = server.broadcast_tx();
    let snapshot_tx = server.snapshot_tx();

    // Pre-populate snapshot before the server starts so the client sees it on connect.
    snapshot_tx.send_replace(vec![
        r#"{"snap":1}"#.to_string(),
        r#"{"snap":2}"#.to_string(),
    ]);

    let (listener, addr) = bind_loopback();
    tokio::spawn(server.run(listener));

    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = connect_ws(addr).await;

    // The client must first receive the two snapshot frames.
    let frame1 = client.next().await.expect("frame1").expect("frame1 ok");
    let frame2 = client.next().await.expect("frame2").expect("frame2 ok");

    match frame1 {
        Message::Text(t) => assert_eq!(t.as_str(), r#"{"snap":1}"#),
        other => panic!("unexpected frame1: {other:?}"),
    }
    match frame2 {
        Message::Text(t) => assert_eq!(t.as_str(), r#"{"snap":2}"#),
        other => panic!("unexpected frame2: {other:?}"),
    }

    // Now send a live broadcast — it should arrive AFTER snapshot frames.
    let live = r#"{"live":true}"#.to_string();
    tx.send(live.clone()).expect("send live");

    let frame3 = client.next().await.expect("frame3").expect("frame3 ok");
    match frame3 {
        Message::Text(t) => assert_eq!(t.as_str(), live),
        other => panic!("unexpected frame3: {other:?}"),
    }
}

// ── Test 4: pre-handshake broadcast is not replayed after snapshot ─────────────

#[tokio::test]
async fn test_pre_handshake_broadcast_is_not_replayed_after_snapshot() {
    let server = WsServer::new(16);
    let tx = server.broadcast_tx();
    let snapshot_tx = server.snapshot_tx();

    snapshot_tx.send_replace(vec![r#"{"snap":1}"#.to_string()]);

    let (listener, addr) = bind_loopback();
    tokio::spawn(server.run(listener));

    tokio::time::sleep(Duration::from_millis(50)).await;

    // Open TCP so the server accepts the socket, but delay WS handshake.
    let tcp = TcpStream::connect(addr).await.expect("tcp connect");
    tokio::time::sleep(Duration::from_millis(50)).await;

    // Publish before handshake completion; with consistency-first sequencing there
    // is no live receiver yet, so this update is intentionally not queued.
    let stale = r#"{"stale":true}"#.to_string();
    assert!(
        tx.send(stale).is_err(),
        "pre-handshake broadcast should have no receivers"
    );

    let url = format!("ws://{addr}");
    let (mut client, _response) = client_async(url, tcp).await.expect("ws handshake");

    // Client receives snapshot first.
    let frame1 = client.next().await.expect("frame1").expect("frame1 ok");
    match frame1 {
        Message::Text(t) => assert_eq!(t.as_str(), r#"{"snap":1}"#),
        other => panic!("unexpected frame1: {other:?}"),
    }

    // No pre-handshake stale message should be replayed.
    let no_frame = timeout(Duration::from_millis(150), client.next()).await;
    assert!(
        no_frame.is_err(),
        "expected no replayed pre-handshake frame after snapshot delivery"
    );

    // New live message should still be forwarded.
    let live = r#"{"live":true}"#.to_string();
    tx.send(live.clone()).expect("send live broadcast");

    let frame2 = client.next().await.expect("frame2").expect("frame2 ok");
    match frame2 {
        Message::Text(t) => assert_eq!(t.as_str(), live),
        other => panic!("unexpected frame2: {other:?}"),
    }
}

// ── Test 5: close frame triggers prompt server-side handler exit ──────────────

#[tokio::test]
async fn test_close_frame_drops_broadcast_receiver_promptly() {
    let server = WsServer::new(16);
    let tx = server.broadcast_tx();

    let (listener, addr) = bind_loopback();
    tokio::spawn(server.run(listener));

    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = connect_ws(addr).await;

    wait_for_receiver_count(&tx, 1, Duration::from_secs(1)).await;

    client
        .send(Message::Close(None))
        .await
        .expect("send close frame");

    let close_reply = timeout(Duration::from_secs(1), client.next())
        .await
        .expect("client should receive server close reply before timeout");
    assert!(
        matches!(close_reply, Some(Ok(Message::Close(_)))),
        "expected clean server close reply frame, got {close_reply:?}"
    );

    wait_for_receiver_count(&tx, 0, Duration::from_secs(1)).await;
}

// ── Test 6: latest snapshot value is replayed for late joiners ────────────────

#[tokio::test]
async fn test_latest_snapshot_replayed_on_connect() {
    let server = WsServer::new(16);
    let snapshot_tx = server.snapshot_tx();

    snapshot_tx.send_replace(vec![r#"{"snap":"old"}"#.to_string()]);
    snapshot_tx.send_replace(vec![r#"{"snap":"new"}"#.to_string()]);

    let (listener, addr) = bind_loopback();
    tokio::spawn(server.run(listener));

    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = connect_ws(addr).await;

    let frame = client.next().await.expect("frame").expect("frame ok");
    match frame {
        Message::Text(t) => assert_eq!(t.as_str(), r#"{"snap":"new"}"#),
        other => panic!("unexpected frame: {other:?}"),
    }
}

// ── Test 7: shutdown handle stops accept loop promptly ───────────────────────

#[tokio::test]
async fn test_shutdown_handle_stops_server_run_loop() {
    let server = WsServer::new(16);
    let shutdown = server.shutdown_handle();

    let (listener, _addr) = bind_loopback();
    let run_handle = tokio::spawn(server.run(listener));

    tokio::time::sleep(Duration::from_millis(50)).await;
    shutdown.trigger();

    timeout(Duration::from_secs(1), run_handle)
        .await
        .expect("run loop should exit after shutdown signal")
        .expect("run task should not panic");
}

// ── Test 8: shutdown sends close and drops broadcast receiver ─────────────────

#[tokio::test]
async fn test_shutdown_sends_close_and_drops_receiver() {
    let server = WsServer::new(16);
    let tx = server.broadcast_tx();
    let shutdown = server.shutdown_handle();

    let (listener, addr) = bind_loopback();
    let run_handle = tokio::spawn(server.run(listener));

    tokio::time::sleep(Duration::from_millis(50)).await;

    let _stalled_handshake = tokio::net::TcpStream::connect(addr)
        .await
        .expect("connect raw tcp without completing ws handshake");
    let mut client = connect_ws(addr).await;

    wait_for_receiver_count(&tx, 1, Duration::from_secs(1)).await;

    shutdown.trigger();

    let close_or_eof = timeout(Duration::from_secs(1), client.next())
        .await
        .expect("client should observe server shutdown");

    match close_or_eof {
        Some(Ok(Message::Close(_))) | None => {}
        other => panic!("expected close frame or EOF after shutdown, got {other:?}"),
    }

    wait_for_receiver_count(&tx, 0, Duration::from_secs(1)).await;

    timeout(Duration::from_secs(1), run_handle)
        .await
        .expect("run loop should exit after shutdown signal")
        .expect("run task should not panic");
}

// ── Test 9: stalled client causes send timeout and disconnect ────────────────

#[tokio::test]
async fn test_stalled_client_causes_send_timeout_and_disconnect() {
    let server = WsServer::new(128);
    let tx = server.broadcast_tx();

    let (listener, addr) = bind_loopback();
    tokio::spawn(server.run(listener));

    tokio::time::sleep(Duration::from_millis(50)).await;

    let _client = connect_ws(addr).await;

    wait_for_receiver_count(&tx, 1, Duration::from_secs(1)).await;

    // Send a bunch of large messages to fill up the TCP buffer.
    // Because the client stops reading, the server's OS send buffer will fill,
    // causing the server-side tokio sender.send() to block and eventually hit
    // WS_SEND_TIMEOUT (5 seconds).
    let big_msg = "X".repeat(512 * 1024); // 512 KB

    for _ in 0..64 {
        let _ = tx.send(big_msg.clone());
        tokio::time::sleep(Duration::from_millis(5)).await;
    }

    // Wait for the server to drop the client due to send timeout.
    // The timeout is 5 seconds, so wait up to 10 seconds to be safe.
    wait_for_receiver_count(&tx, 0, Duration::from_secs(10)).await;
}

// ── Test 10: client Ping flushes Pong immediately while broadcast is idle ────

#[tokio::test]
async fn test_ping_flushes_pong_when_broadcast_is_idle() {
    let server = WsServer::new(16);
    let tx = server.broadcast_tx();

    let (listener, addr) = bind_loopback();
    tokio::spawn(server.run(listener));

    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut client = connect_ws(addr).await;

    wait_for_receiver_count(&tx, 1, Duration::from_secs(1)).await;

    client
        .send(Message::Ping(b"keepalive".as_slice().into()))
        .await
        .expect("send ping frame");

    let pong = timeout(Duration::from_secs(1), client.next())
        .await
        .expect("client should receive Pong reply while broadcast stream is idle")
        .expect("expected frame")
        .expect("frame ok");

    match pong {
        Message::Pong(payload) => assert_eq!(payload.as_ref(), b"keepalive"),
        other => panic!("expected Pong frame, got {other:?}"),
    }
}
