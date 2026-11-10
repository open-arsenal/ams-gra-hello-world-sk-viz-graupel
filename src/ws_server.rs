//! WebSocket broadcast server with snapshot-first delivery.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Notify, broadcast, watch};
use tokio::task::JoinSet;
use tokio::time::timeout;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tracing::{info, warn};

/// Default broadcast channel capacity.
pub const DEFAULT_CHANNEL_CAPACITY: usize = 32768;

/// Timeout for attempting to send a WebSocket frame.
const WS_SEND_TIMEOUT: Duration = Duration::from_secs(5);

/// Timeout for attempting to send a WebSocket close frame during shutdown.
const WS_CLOSE_TIMEOUT: Duration = Duration::from_secs(1);

/// Handle for requesting server shutdown.
#[derive(Clone)]
pub struct WsServerShutdown {
    shutdown: watch::Sender<bool>,
}

impl WsServerShutdown {
    /// Stop accepts and tell client handlers to close.
    pub fn trigger(&self) {
        let _ = self.shutdown.send(true);
    }
}

/// WebSocket server for snapshot and live CZML fan-out.
pub struct WsServer {
    broadcast: broadcast::Sender<String>,
    snapshot: watch::Sender<Vec<String>>,
    shutdown: watch::Sender<bool>,
}

impl WsServer {
    /// Create a server with empty snapshot state.
    pub fn new(capacity: usize) -> Self {
        let (broadcast, _) = broadcast::channel(capacity);
        let (snapshot, _) = watch::channel(Vec::new());
        let (shutdown, _) = watch::channel(false);
        Self {
            broadcast,
            snapshot,
            shutdown,
        }
    }

    /// Create a server with default channel capacity.
    pub fn with_defaults() -> Self {
        Self::new(DEFAULT_CHANNEL_CAPACITY)
    }

    /// Clone the sender for live broadcast packets.
    pub fn broadcast_tx(&self) -> broadcast::Sender<String> {
        self.broadcast.clone()
    }

    /// Clone the sender for full-snapshot updates.
    pub fn snapshot_tx(&self) -> watch::Sender<Vec<String>> {
        self.snapshot.clone()
    }

    /// Return a shutdown handle for this server.
    pub fn shutdown_handle(&self) -> WsServerShutdown {
        WsServerShutdown {
            shutdown: self.shutdown.clone(),
        }
    }

    /// Run the accept loop until shutdown is requested.
    pub async fn run(self, listener: TcpListener) {
        let mut shutdown_rx = self.shutdown.subscribe();
        let mut client_tasks = JoinSet::new();

        loop {
            if *shutdown_rx.borrow() {
                info!("ws shutdown requested");
                break;
            }

            tokio::select! {
                changed = shutdown_rx.changed() => {
                    match changed {
                        Ok(()) => {
                            if *shutdown_rx.borrow() {
                                info!("ws shutdown requested");
                                break;
                            }
                        }
                        Err(_) => {
                            // Shutdown sender dropped; stop server loop.
                            break;
                        }
                    }
                }
                Some(result) = client_tasks.join_next() => {
                    if let Err(e) = result {
                        warn!(error = %e, "ws client task join error");
                    }
                }
                accept_result = listener.accept() => {
                    match accept_result {
                        Ok((stream, peer_addr)) => {
                            let _ = stream.set_nodelay(true);
                            let broadcast = self.broadcast.clone();
                            let snapshot = self.snapshot.clone();
                            let shutdown = self.shutdown.clone();
                            client_tasks.spawn(handle_client(
                                stream,
                                peer_addr,
                                snapshot,
                                broadcast,
                                shutdown,
                            ));
                        }
                        Err(e) => {
                            warn!(error = %e, "ws accept error");
                        }
                    }
                }
            }
        }

        // Ensure every client handler observes shutdown, then wait for exits.
        let _ = self.shutdown.send(true);

        while let Some(result) = client_tasks.join_next().await {
            if let Err(e) = result {
                warn!(error = %e, "ws client task join error");
            }
        }

        info!("ws server shutdown complete");
    }
}

/// Serve one client connection until either side closes.
async fn handle_client(
    stream: TcpStream,
    peer_addr: SocketAddr,
    snapshot_tx: watch::Sender<Vec<String>>,
    broadcast_tx: broadcast::Sender<String>,
    shutdown_tx: watch::Sender<bool>,
) {
    info!(peer = %peer_addr, "ws client connected");

    let ws_stream = match tokio_tungstenite::accept_async(stream).await {
        Ok(ws) => ws,
        Err(e) => {
            warn!(peer = %peer_addr, error = %e, "ws handshake failed");
            return;
        }
    };

    let (mut sender, receiver): (
        SplitSink<WebSocketStream<TcpStream>, Message>,
        SplitStream<WebSocketStream<TcpStream>>,
    ) = ws_stream.split();

    let shutdown_rx = shutdown_tx.subscribe();
    if *shutdown_rx.borrow() {
        send_close_frame(&mut sender, peer_addr).await;
        info!(peer = %peer_addr, "ws client disconnected");
        return;
    }

    // Subscribe to live updates *before* fetching the snapshot
    // to ensure no updates are missed while we transmit the snapshot over the network.
    // Duplicate updates are fine because CZML operations are idempotent by entity ID.
    let live_rx = broadcast_tx.subscribe();

    let snapshot_rx = snapshot_tx.subscribe();
    let snapshot_packets = snapshot_rx.borrow().clone();
    for packet in &snapshot_packets {
        if *shutdown_rx.borrow() {
            send_close_frame(&mut sender, peer_addr).await;
            info!(peer = %peer_addr, "ws client disconnected");
            return;
        }

        match timeout(
            WS_SEND_TIMEOUT,
            sender.send(Message::Text(packet.clone().into())),
        )
        .await
        {
            Ok(Err(e)) => {
                warn!(peer = %peer_addr, error = %e, "ws send failed");
                return;
            }
            Err(_) => {
                warn!(peer = %peer_addr, "ws send timed out");
                return;
            }
            Ok(Ok(())) => {}
        }
    }

    let ping_notify = Arc::new(Notify::new());
    let inbound_ping_notify = Arc::clone(&ping_notify);

    let closed_by_client = tokio::select! {
        closed_by_client = drain_inbound_messages(receiver, inbound_ping_notify, peer_addr) => closed_by_client,
        () = forward_broadcast_messages(&mut sender, live_rx, shutdown_rx, &ping_notify, peer_addr) => false,
    };

    if closed_by_client {
        flush_close_handshake(&mut sender, peer_addr).await;
    }

    info!(peer = %peer_addr, "ws client disconnected");
}

/// Drain inbound client frames so close/error/EOF is observed promptly.
///
/// Returns `true` when the client initiated a WebSocket close handshake so the
/// caller can flush the queued close reply before dropping the sink.
async fn drain_inbound_messages(
    mut receiver: SplitStream<WebSocketStream<TcpStream>>,
    ping_notify: Arc<Notify>,
    peer_addr: SocketAddr,
) -> bool {
    loop {
        match receiver.next().await {
            Some(Ok(Message::Close(_))) => return true,
            Some(Ok(Message::Ping(_))) => {
                ping_notify.notify_one();
            }
            None => return false,
            Some(Ok(_)) => {}
            Some(Err(e)) => {
                warn!(peer = %peer_addr, error = %e, "ws recv failed");
                return false;
            }
        }
    }
}

/// Flush the outbound WebSocket close handshake after a client-initiated close.
async fn flush_close_handshake(
    sender: &mut SplitSink<WebSocketStream<TcpStream>, Message>,
    peer_addr: SocketAddr,
) {
    match timeout(WS_CLOSE_TIMEOUT, sender.close()).await {
        Ok(
            Ok(())
            | Err(
                tokio_tungstenite::tungstenite::Error::ConnectionClosed
                | tokio_tungstenite::tungstenite::Error::AlreadyClosed,
            ),
        ) => {}
        Ok(Err(e)) => {
            warn!(peer = %peer_addr, error = %e, "ws close flush failed");
        }
        Err(_) => {
            warn!(peer = %peer_addr, "ws close flush timed out");
        }
    }
}

/// Send a best-effort close frame to a client connection.
async fn send_close_frame(
    sender: &mut SplitSink<WebSocketStream<TcpStream>, Message>,
    peer_addr: SocketAddr,
) {
    match timeout(WS_CLOSE_TIMEOUT, sender.send(Message::Close(None))).await {
        Ok(
            Ok(())
            | Err(
                tokio_tungstenite::tungstenite::Error::ConnectionClosed
                | tokio_tungstenite::tungstenite::Error::AlreadyClosed,
            ),
        ) => {}
        Ok(Err(e)) => {
            warn!(peer = %peer_addr, error = %e, "ws close send failed");
        }
        Err(_) => {
            warn!(peer = %peer_addr, "ws close send timed out");
        }
    }
    flush_close_handshake(sender, peer_addr).await;
}

/// Forward broadcast channel messages to a connected WebSocket sender.
async fn forward_broadcast_messages(
    sender: &mut SplitSink<WebSocketStream<TcpStream>, Message>,
    mut rx: broadcast::Receiver<String>,
    mut shutdown_rx: watch::Receiver<bool>,
    ping_notify: &Notify,
    peer_addr: SocketAddr,
) {
    loop {
        if *shutdown_rx.borrow() {
            send_close_frame(sender, peer_addr).await;
            return;
        }

        tokio::select! {
            changed = shutdown_rx.changed() => {
                if matches!(changed, Ok(())) {
                    if *shutdown_rx.borrow() {
                        send_close_frame(sender, peer_addr).await;
                        return;
                    }
                } else {
                    send_close_frame(sender, peer_addr).await;
                    return;
                }
            }
            () = ping_notify.notified() => {
                match timeout(WS_SEND_TIMEOUT, sender.flush()).await {
                    Ok(Err(e)) => {
                        warn!(peer = %peer_addr, error = %e, "ws pong flush failed");
                        return;
                    }
                    Err(_) => {
                        warn!(peer = %peer_addr, "ws pong flush timed out");
                        return;
                    }
                    Ok(Ok(())) => {}
                }
            }
            recv_result = rx.recv() => {
                match recv_result {
                    Ok(msg) => {
                        match timeout(WS_SEND_TIMEOUT, sender.send(Message::Text(msg.into()))).await {
                            Ok(Err(e)) => {
                                warn!(peer = %peer_addr, error = %e, "ws send failed");
                                return;
                            }
                            Err(_) => {
                                warn!(peer = %peer_addr, "ws send timed out");
                                return;
                            }
                            Ok(Ok(())) => {}
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(n)) => {
                        warn!(peer = %peer_addr, skipped = n, "ws broadcast lagged");
                        // Continue — lagged clients catch up rather than disconnect.
                    }
                    Err(broadcast::error::RecvError::Closed) => {
                        // Sender dropped; server is shutting down.
                        return;
                    }
                }
            }
        }
    }
}
