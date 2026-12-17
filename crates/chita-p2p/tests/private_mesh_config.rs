use chita_core::config::NetworkConfig;
use chita_p2p::{MeshError, PrivateMesh, PrivateMeshConfig};
use libp2p::identity;

fn network_config(listen_addr: &str, bootstrap_peers: &[&str]) -> NetworkConfig {
    NetworkConfig {
        listen_addr: Some(listen_addr.to_string()),
        bootstrap_peers: bootstrap_peers.iter().map(|addr| addr.to_string()).collect(),
    }
}

#[test]
fn accepts_private_netbird_listen_and_bootstrap_addresses() {
    let network = network_config(
        "/ip4/10.240.0.12/udp/4001/quic-v1",
        &["/ip4/100.100.0.21/tcp/4001"],
    );

    let config = PrivateMeshConfig::try_from(&network).unwrap();

    assert_eq!(
        config.listen_address().to_string(),
        "/ip4/10.240.0.12/udp/4001/quic-v1"
    );
    assert_eq!(
        config.bootstrap_peers()[0].to_string(),
        "/ip4/100.100.0.21/tcp/4001"
    );
    assert_eq!(config.connectivity().unwrap().len(), 1);
}

#[test]
fn reports_unavailable_without_bootstrap_peers_instead_of_falling_back() {
    let network = network_config("/ip4/10.240.0.12/tcp/4001", &[]);
    let config = PrivateMeshConfig::try_from(&network).unwrap();

    assert!(matches!(
        config.connectivity(),
        Err(MeshError::ConnectivityUnavailable)
    ));
}

#[test]
fn rejects_public_overlay_addresses() {
    let network = network_config(
        "/ip4/10.240.0.12/tcp/4001",
        &["/ip4/8.8.8.8/tcp/4001"],
    );

    assert!(matches!(
        PrivateMeshConfig::try_from(&network),
        Err(MeshError::NonPrivateAddress(_))
    ));
}

#[test]
fn rejects_dns_overlay_addresses() {
    let network = network_config(
        "/ip4/10.240.0.12/tcp/4001",
        &["/dns4/peer.netbird.example/tcp/4001"],
    );

    assert!(matches!(
        PrivateMeshConfig::try_from(&network),
        Err(MeshError::NonPrivateAddress(_))
    ));
}

#[test]
fn rejects_public_listen_addresses() {
    let network = network_config(
        "/ip4/8.8.8.8/tcp/4001",
        &["/ip4/10.240.0.21/tcp/4001"],
    );

    assert!(matches!(
        PrivateMeshConfig::try_from(&network),
        Err(MeshError::NonPrivateAddress(_))
    ));
}

#[test]
fn accepts_private_ipv6_overlay_addresses() {
    let network = network_config(
        "/ip6/fd00::12/tcp/4001",
        &["/ip6/fd00::21/udp/4001/quic-v1"],
    );

    let config = PrivateMeshConfig::try_from(&network).unwrap();

    assert_eq!(
        config.listen_address().to_string(),
        "/ip6/fd00::12/tcp/4001"
    );
    assert_eq!(config.connectivity().unwrap().len(), 1);
}

#[test]
fn rejects_chita_circuit_relay_addresses() {
    let network = network_config(
        "/ip4/10.240.0.12/tcp/4001",
        &["/ip4/100.100.0.21/tcp/4001/p2p-circuit"],
    );

    assert!(matches!(
        PrivateMeshConfig::try_from(&network),
        Err(MeshError::CircuitRelayNotAllowed)
    ));
}

#[test]
fn rejects_missing_private_listen_address() {
    let network = NetworkConfig {
        listen_addr: None,
        bootstrap_peers: vec!["/ip4/10.240.0.21/tcp/4001".to_string()],
    };

    assert!(matches!(
        PrivateMeshConfig::try_from(&network),
        Err(MeshError::ListenAddressRequired)
    ));
}

#[test]
fn swarm_uses_the_supplied_libp2p_identity() {
    let network = network_config(
        "/ip4/10.240.0.12/tcp/4001",
        &["/ip4/10.240.0.21/tcp/4001"],
    );
    let config = PrivateMeshConfig::try_from(&network).unwrap();
    let identity = identity::Keypair::generate_ed25519();
    let expected_peer_id = identity.public().to_peer_id();

    let mesh = PrivateMesh::new(config, identity).unwrap();

    assert_eq!(mesh.local_peer_id(), &expected_peer_id);
}

#[test]
fn start_with_no_bootstrap_does_not_open_listeners_or_fallback() {
    let network = network_config("/ip4/10.240.0.12/tcp/4001", &[]);
    let config = PrivateMeshConfig::try_from(&network).unwrap();
    let mut mesh = PrivateMesh::new(config, identity::Keypair::generate_ed25519()).unwrap();

    assert_eq!(
        mesh.start(),
        Err(MeshError::ConnectivityUnavailable)
    );
    assert!(mesh.swarm_mut().listeners().next().is_none());
}
