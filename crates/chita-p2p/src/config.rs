use chita_core::config::NetworkConfig;
use libp2p::multiaddr::{Multiaddr, Protocol};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::str::FromStr;
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum MeshError {
    #[error("a private NetBird listen address is required")]
    ListenAddressRequired,
    #[error("invalid multiaddress `{0}`")]
    InvalidMultiaddr(String),
    #[error("address is not a private NetBird overlay address: {0}")]
    NonPrivateAddress(String),
    #[error("CHITA Circuit Relay addresses are not supported")]
    CircuitRelayNotAllowed,
    #[error("address must use TCP or UDP with QUIC: {0}")]
    UnsupportedTransport(String),
    #[error("no private bootstrap peers are configured; peer connectivity is unavailable")]
    ConnectivityUnavailable,
    #[error("failed to construct libp2p swarm: {0}")]
    SwarmConstruction(String),
    #[error("failed to listen on private overlay address: {0}")]
    Listen(String),
    #[error("failed to dial private bootstrap peer: {0}")]
    Dial(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrivateMeshConfig {
    listen_address: Multiaddr,
    bootstrap_peers: Vec<Multiaddr>,
}

impl PrivateMeshConfig {
    pub fn listen_address(&self) -> &Multiaddr {
        &self.listen_address
    }

    pub fn bootstrap_peers(&self) -> &[Multiaddr] {
        &self.bootstrap_peers
    }

    pub fn connectivity(&self) -> Result<&[Multiaddr], MeshError> {
        if self.bootstrap_peers.is_empty() {
            return Err(MeshError::ConnectivityUnavailable);
        }

        Ok(&self.bootstrap_peers)
    }
}

impl TryFrom<&NetworkConfig> for PrivateMeshConfig {
    type Error = MeshError;

    fn try_from(network: &NetworkConfig) -> Result<Self, Self::Error> {
        let listen_address = network
            .listen_addr
            .as_deref()
            .ok_or(MeshError::ListenAddressRequired)?;
        let listen_address = parse_private_address(listen_address)?;

        let bootstrap_peers = network
            .bootstrap_peers
            .iter()
            .map(|address| parse_private_address(address))
            .collect::<Result<Vec<_>, _>>()?;

        Ok(Self {
            listen_address,
            bootstrap_peers,
        })
    }
}

fn parse_private_address(address: &str) -> Result<Multiaddr, MeshError> {
    let address = Multiaddr::from_str(address)
        .map_err(|_| MeshError::InvalidMultiaddr(address.to_string()))?;

    let protocols = address.iter().collect::<Vec<_>>();
    if protocols
        .iter()
        .any(|protocol| matches!(protocol, Protocol::P2pCircuit))
    {
        return Err(MeshError::CircuitRelayNotAllowed);
    }

    let is_private = match protocols.first() {
        Some(Protocol::Ip4(ip)) => is_private_ipv4(*ip),
        Some(Protocol::Ip6(ip)) => is_private_ipv6(*ip),
        _ => false,
    };
    if !is_private {
        return Err(MeshError::NonPrivateAddress(address.to_string()));
    }

    if !has_supported_transport(&protocols) {
        return Err(MeshError::UnsupportedTransport(address.to_string()));
    }

    Ok(address)
}

fn is_private_ipv4(address: Ipv4Addr) -> bool {
    let octets = address.octets();
    address.is_private() || (octets[0] == 100 && (64..=127).contains(&octets[1]))
}

fn is_private_ipv6(address: Ipv6Addr) -> bool {
    address.octets()[0] & 0xfe == 0xfc
}

fn has_supported_transport(protocols: &[Protocol<'_>]) -> bool {
    let mut has_udp = false;
    let mut has_quic = false;

    for protocol in protocols {
        match protocol {
            Protocol::Tcp(_) => return true,
            Protocol::Udp(_) => has_udp = true,
            Protocol::QuicV1 if has_udp => has_quic = true,
            _ => {}
        }
    }

    has_udp && has_quic
}
