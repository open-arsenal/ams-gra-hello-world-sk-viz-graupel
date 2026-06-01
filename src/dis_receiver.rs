//! UDP DIS receiver and datagram parser.

use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use anyhow::Context;
use socket2::{Domain, Protocol, Socket, Type};

use crate::config::DisConfig;

/// Maximum UDP datagram payload size (including DIS PDU bundles) accepted per receive.
const MAX_DIS_DATAGRAM_BYTES: usize = 65_535;

/// Receives UDP datagrams and parses contained DIS PDUs.
pub struct DisReceiver {
    socket: std::net::UdpSocket,
    buffer: Vec<u8>,
}

impl DisReceiver {
    /// Create and bind the UDP socket from DIS config.
    pub fn new(config: &DisConfig) -> anyhow::Result<Self> {
        let addr: Ipv4Addr = config
            .multicast_addr
            .parse()
            .with_context(|| format!("parsing multicast_addr: {}", config.multicast_addr))?;

        let is_multicast = addr.octets()[0] >= 224 && addr.octets()[0] <= 239;

        // Resolve the interface address.
        //   - For multicast: defaults to INADDR_ANY (OS picks default route).
        //   - For unicast (e.g. 127.0.0.1 loopback): defaults to the target
        //     address so the socket binds to the correct interface.
        let iface: Ipv4Addr = config
            .multicast_iface
            .as_deref()
            .map(|s| {
                s.parse()
                    .with_context(|| format!("parsing multicast_iface: {s}"))
            })
            .transpose()?
            .unwrap_or(if is_multicast {
                Ipv4Addr::UNSPECIFIED
            } else {
                addr
            });

        // Create the raw socket via socket2 so we can set SO_REUSEADDR before
        // binding (std::net::UdpSocket doesn't expose this pre-bind).
        let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))
            .context("create UDP socket")?;
        sock.set_reuse_address(true).context("SO_REUSEADDR")?;

        // Bind to INADDR_ANY for multicast (required for group membership) or
        // to the specific address for unicast loopback.
        let bind_addr: SocketAddr = SocketAddr::new(
            if is_multicast {
                std::net::IpAddr::V4(Ipv4Addr::UNSPECIFIED)
            } else {
                std::net::IpAddr::V4(iface)
            },
            config.port,
        );
        sock.bind(&bind_addr.into())
            .with_context(|| format!("bind UDP socket to {bind_addr}"))?;

        if is_multicast {
            sock.join_multicast_v4(&addr, &iface)
                .with_context(|| format!("join multicast group {addr} on iface {iface}"))?;
        }

        let udp: std::net::UdpSocket = sock.into();

        tracing::info!(
            dis_addr = %config.multicast_addr,
            mode = if is_multicast { "multicast" } else { "unicast" },
            bind = %bind_addr,
            port = config.port,
            "DIS receiver bound"
        );

        Ok(Self {
            socket: udp,
            buffer: vec![0_u8; MAX_DIS_DATAGRAM_BYTES],
        })
    }

    /// Set a read timeout for datagram receive.
    pub fn set_read_timeout(&self, timeout: Duration) -> anyhow::Result<()> {
        self.socket
            .set_read_timeout(Some(timeout))
            .context("set_read_timeout on UDP socket")
    }

    /// Receive one datagram and parse all PDUs from it.
    pub fn recv_pdu(&mut self) -> anyhow::Result<Option<Vec<dis_rs::model::Pdu>>> {
        let len = match self.socket.recv(&mut self.buffer) {
            Ok(n) => n,
            Err(e)
                if e.kind() == io::ErrorKind::WouldBlock || e.kind() == io::ErrorKind::TimedOut =>
            {
                return Ok(None);
            }
            Err(e) => {
                return Err(anyhow::anyhow!("recv UDP datagram: {e}"));
            }
        };

        let pdus = dis_rs::parse(&self.buffer[..len]).map_err(|e| {
            tracing::warn!(datagram_len = len, error = %e, "DIS parse error");
            anyhow::anyhow!("dis_rs::parse failed: {e}")
        })?;

        let pdus = classify_parsed_pdus(pdus, len);
        Ok(Some(pdus))
    }
}

/// Normalize parse output classification for datagrams containing no actionable PDUs.
fn classify_parsed_pdus(
    pdus: Vec<dis_rs::model::Pdu>,
    datagram_len: usize,
) -> Vec<dis_rs::model::Pdu> {
    if pdus.is_empty() {
        tracing::debug!(datagram_len, "DIS parse returned 0 PDUs");
    }
    pdus
}

#[cfg(test)]
mod tests {
    use super::classify_parsed_pdus;

    #[test]
    fn empty_parse_is_non_error_and_returns_empty_vec() {
        let parsed = classify_parsed_pdus(Vec::new(), 128);
        assert!(parsed.is_empty());
    }
}
