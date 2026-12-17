use crate::config::{MeshError, PrivateMeshConfig};
use crate::sync::{SyncRequest, SyncResponse, SYNC_PROTOCOL};
use futures::StreamExt;
use libp2p::{
    identity::Keypair, noise, ping, request_response, swarm::NetworkBehaviour, tcp, yamux, Swarm,
    SwarmBuilder,
};
use std::time::Duration;

#[derive(NetworkBehaviour)]
#[behaviour(to_swarm = "MeshBehaviourEvent")]
pub struct MeshBehaviour {
    pub ping: ping::Behaviour,
    pub sync: request_response::cbor::Behaviour<SyncRequest, SyncResponse>,
}

#[derive(Debug)]
pub enum MeshBehaviourEvent {
    Ping(ping::Event),
    Sync(request_response::Event<SyncRequest, SyncResponse>),
}

impl From<ping::Event> for MeshBehaviourEvent {
    fn from(value: ping::Event) -> Self {
        Self::Ping(value)
    }
}

impl From<request_response::Event<SyncRequest, SyncResponse>> for MeshBehaviourEvent {
    fn from(value: request_response::Event<SyncRequest, SyncResponse>) -> Self {
        Self::Sync(value)
    }
}

pub type PrivateMeshSwarm = Swarm<MeshBehaviour>;

pub struct PrivateMesh {
    config: PrivateMeshConfig,
    swarm: PrivateMeshSwarm,
}

impl PrivateMesh {
    pub fn new(config: PrivateMeshConfig, identity: Keypair) -> Result<Self, MeshError> {
        let swarm = SwarmBuilder::with_existing_identity(identity)
            .with_tokio()
            .with_tcp(
                tcp::Config::default(),
                noise::Config::new,
                yamux::Config::default,
            )
            .map_err(|e| MeshError::SwarmConstruction(e.to_string()))?
            .with_quic()
            .with_behaviour(|_| MeshBehaviour {
                ping: ping::Behaviour::default(),
                sync: request_response::cbor::Behaviour::new(
                    [(libp2p::StreamProtocol::new(SYNC_PROTOCOL), request_response::ProtocolSupport::Full)],
                    request_response::Config::default().with_request_timeout(Duration::from_secs(30)),
                ),
            })
            .map_err(|e| MeshError::SwarmConstruction(e.to_string()))?
            .with_swarm_config(|cfg| cfg.with_idle_connection_timeout(Duration::from_secs(120)))
            .build();
        Ok(Self { config, swarm })
    }

    pub fn local_peer_id(&self) -> &libp2p::PeerId {
        self.swarm.local_peer_id()
    }

    pub fn start(&mut self) -> Result<(), MeshError> {
        self.config.connectivity()?;
        self.swarm
            .listen_on(self.config.listen_address().clone())
            .map_err(|e| MeshError::Listen(e.to_string()))?;
        for peer in self.config.bootstrap_peers() {
            self.swarm
                .dial(peer.clone())
                .map_err(|e| MeshError::Dial(e.to_string()))?;
        }
        Ok(())
    }

    pub fn swarm_mut(&mut self) -> &mut PrivateMeshSwarm {
        &mut self.swarm
    }

    pub async fn next_event(&mut self) -> libp2p::swarm::SwarmEvent<MeshBehaviourEvent> {
        self.swarm.select_next_some().await
    }
}
