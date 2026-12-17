# Exploration: Phase 2 — P2P Networking & Event Sourcing

## Current State

### Foundation (Phase 1) — Complete
Phase 1 established the core foundation:
- **chita-core**: Zero-dependency types (ObjectId, PeerId, Signature, etc.) and traits (ObjectStore, Storage, IdentityProvider, Signer, Verifier)
- **chita-identity**: Ed25519 keypairs, DID:key derivation, encrypted keystore (age/Argon2), CLI commands
- **chita-protocol**: CBOR (primary), MessagePack (P2P), JSON (CLI) codecs; wire format v1 with ProtocolMessage (Hello, Want, Have, Objects, Request, Response)
- **chita-object-store**: FsObjectStore (content-addressable, BLAKE3), optional RocksDB, Packfile v1 with delta compression + CRC32C
- **chita-storage**: Unified Storage trait combining object store, SQLite index (staging area), config, transactions (WAL mode)
- **chita-repository**: Repository operations (init, add, commit, status, log, diff, merge, checkout) with transactional semantics
- **chita-cli**: Commands wired to implementations (init, add, commit, status, log, show, identity, config)

### Phase 2 Crates — Empty Stubs
- **chita-p2p**: Only `// chita-p2p - Chita distributed VCS crate` in lib.rs; Cargo.toml declares libp2p 0.54 deps (QUIC, Kademlia, GossipSub, Relay, AutoNAT, Identify, Ping, DNS, WebRTC)
- **chita-events**: Only `// chita-events - Chita distributed VCS crate` in lib.rs; Cargo.toml declares serde, tokio, uuid, chrono

### Storage Schema — Events Table Ready
`chita-storage` migrations/001_initial.sql includes an `events` table:
```sql
CREATE TABLE events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    event_type TEXT NOT NULL,
    payload BLOB NOT NULL,  -- CBOR serialized
    timestamp INTEGER NOT NULL DEFAULT (strftime('%s', 'now'))
);
CREATE INDEX idx_events_type ON events(event_type);
CREATE INDEX idx_events_timestamp ON events(timestamp);
```

---

## Affected Areas

| Path | Impact | Description |
|------|--------|-------------|
| `crates/chita-p2p/src/` | New | libp2p Swarm, behaviours, network stack |
| `crates/chita-events/src/` | New | Event store, projections, snapshots, handlers |
| `crates/chita-storage/src/migrations/` | Extend | Add migrations for event sourcing tables (snapshots, projection checkpoints) |
| `crates/chita-repository/src/` | Extend | Commit hooks → event emission; P2P push/fetch integration |
| `crates/chita-cli/src/` | Extend | P2P commands (connect, sync, peers), event commands |
| `crates/chita-core/src/traits.rs` | Extend | Add NetworkBehaviour, EventStore, Projection traits |
| `crates/chita-protocol/src/` | Extend | P2P protocol messages (sync, fetch, push, gossip) |

---

## Approaches

### 1. chita-p2p — libp2p Network Stack Architecture

#### Approach A: Monolithic Behaviour (Single Swarm with Composite Behaviour)
```rust
// Single behaviour combining all protocols
#[derive(NetworkBehaviour)]
pub struct ChitaBehaviour {
    kad: Kademlia<MemoryStore>,
    gossipsub: Gossipsub,
    relay: relay::client::Behaviour,
    autonat: autonat::Behaviour,
    identify: identify::Behaviour,
    ping: ping::Behaviour,
    // Custom protocol for Chita wire messages
    chita_protocol: ChitaProtocolBehaviour,
}
```
**Pros:**
- Single Swarm, simpler lifecycle management
- Shared peerstore, connection limits
- Direct access to all protocol events in one place
- Easier testing with single Swarm instance

**Cons:**
- Large composite behaviour, harder to maintain
- All protocols coupled in one type
- Compile times increase with many behaviour traits
- Harder to feature-gate protocols independently

**Effort**: Medium

#### Approach B: Modular Swarm per Protocol (Multiple Swarms)
```rust
// Separate Swarms for different concerns
let dht_swarm = SwarmBuilder::...kad(...).build();
let gossip_swarm = SwarmBuilder::...gossipsub(...).build();
let relay_swarm = SwarmBuilder::...relay(...).build();
```
**Pros:**
- Clear separation of concerns
- Independent configuration per protocol
- Can run on different ports/addresses
- Easier to disable/replace individual protocols

**Cons:**
- Complex peerstore synchronization
- Multiple connection pools, resource overhead
- Cross-protocol coordination difficult (e.g., Kademlia discovers peers for GossipSub)
- More complex testing and lifecycle

**Effort**: High

#### Approach C: Layered Architecture (Recommended)
```
chita-p2p/
├── swarm/
│   ├── builder.rs          // SwarmBuilder configuration
│   ├── events.rs           // Unified event enum
│   └── config.rs           // NetworkConfig from chita-core
├── behaviour/
│   ├── kad.rs              // Kademlia DHT wrapper
│   ├── gossipsub.rs        // GossipSub wrapper
│   ├── relay.rs            // Relay client/server
│   ├── autonat.rs          // AutoNAT for NAT detection
│   ├── identify.rs         // Identify protocol
│   └── ping.rs             // Ping for health checks
├── protocol/
│   ├── wire.rs             // Chita protocol over libp2p streams
│   ├── sync.rs             # Sync protocol (fetch/push)
│   └── gossip.rs           # Gossip topics for events
├── discovery/
│   ├── bootstrap.rs        // Bootstrap peers, DNS seeds
│   └── mdns.rs             // Local discovery
└── transport/
    ├── quic.rs             // QUIC config
    ├── webrtc.rs           // WebRTC for browser peers
    └── tcp.rs              // TCP fallback
```

**Pros:**
- Clean separation: transport, discovery, protocols, application
- Each module testable independently
- Feature-gatable (e.g., `webrtc` feature only compiles WebRTC)
- Follows libp2p 0.54 patterns (SwarmBuilder with modular transports)
- Matches chita-core's trait-based architecture

**Cons:**
- More initial setup code
- Need unified event handling across behaviours

**Effort**: Medium-High

---

### 2. libp2p 0.54 Transport Stack Configuration

| Transport | Use Case | Configuration |
|-----------|----------|---------------|
| **QUIC** | Primary transport — NAT traversal, 0-RTT, multiplexing | `with_quic()` with custom idle timeout (30s) |
| **TCP + TLS/Noise + Yamux** | Fallback for non-QUIC peers | `with_tcp()` with TLS + Noise + Yamux |
| **WebSocket** | Browser/Web compatibility | `with_websocket().await?` |
| **WebRTC** | Browser-to-server, browser-to-browser (WASM) | `with_webrtc()` — requires `libp2p-webrtc` |
| **DNS** | DNS-addressable peers | `with_dns().await?` |

**Recommendation**: QUIC as primary, TCP as fallback, WebSocket/WebRTC behind feature flags.

```rust
// Recommended SwarmBuilder pattern for 0.54
let swarm = SwarmBuilder::with_new_identity()
    .with_tokio()
    .with_quic_config(|cfg| {
        cfg.with_idle_timeout_ms(30_000)
           .with_max_idle_timeout_ms(60_000);
    })?
    .with_tcp(
        Default::default(),
        (tls::Config::new, noise::Config::new),
        yamux::Config::default,
    )?
    .with_websocket(
        (tls::Config::new, noise::Config::new),
        yamux::Config::default,
    )
    .await?
    .with_dns()
    .await?
    .with_relay_client(
        noise::Config::new,
        yamux::Config::default,
    )?
    .with_behaviour(|key| ChitaBehaviour::new(key))?
    .with_swarm_config(|c| c.with_idle_connection_timeout(Duration::from_secs(60)))
    .build();
```

---

### 3. Kademlia DHT — Peer Discovery & Content Routing

#### Configuration Options

| Option | Value | Rationale |
|--------|-------|-----------|
| `k_bucket_size` | 20 (default) | Standard Kademlia; balance memory vs. redundancy |
| `replication_factor` | 3 | Store values on 3 closest peers |
| `query_timeout` | 30s | Allow for high-latency paths |
| `record_ttl` | 24h | Peer records expire; republish periodically |
| `mode` | `Mode::Server` | Act as DHT server for bootstrap |

#### Store Backend
- **MemoryStore**: Development/testing only
- **RocksDB-backed**: Production persistence (reuse chita-object-store RocksDB feature)
- **Custom Store**: Wrap chita-storage for unified persistence

```rust
// Recommended: RocksDB store for production
let store = KadStore::new(rocksdb::DB::open(path)?);
let kad = Kademlia::new(local_peer_id, store)
    .set_mode(Some(Mode::Server));
```

#### Bootstrap Strategy
1. **Hardcoded bootstrap peers** in config (trusted seed nodes)
2. **DNS seeds** (`dnsaddr` records) for dynamic discovery
3. **mDNS** for local network discovery (dev only)
4. **Relay peers** for NAT traversal

---

### 4. GossipSub — Event Propagation & Pub/Sub

#### Topics Design
| Topic | Purpose | Message Type |
|-------|---------|--------------|
| `chita/events/v1` | Global event log replication | `EventEnvelope` (CBOR) |
| `chita/refs/v1` | Ref updates (push notifications) | `RefUpdate` |
| `chita/objects/v1` | Object availability announcements | `Have/Want` |
| `chita/peers/v1` | Peer discovery gossip | `PeerInfo` |

#### GossipSub Config (v1.1/v1.2)
```rust
let config = GossipsubConfigBuilder::default()
    .heartbeat_interval(Duration::from_secs(1))  // Faster propagation
    .validation_mode(ValidationMode::Strict)     // Validate all messages
    .message_id_fn(|msg| hash(msg.data))         // Content-based dedup
    .max_transmit_size(1_048_576)                // 1MB max message
    .duplicate_cache_time(Duration::from_secs(600))  // 10 min dedup
    .build()?;
```

#### Message Authenticity
- **Signed**: `MessageAuthenticity::Signed(key)` — verify all messages
- **Author**: `MessageAuthenticity::Author(key)` — lighter, for trusted networks

**Recommendation**: Start with `Author` for internal network, migrate to `Signed` for open network.

---

### 5. Relay v2 & AutoNAT — NAT Traversal

#### Relay Client (All Nodes)
```rust
let relay_config = relay::client::Config::default()
    .with_reservation_ttl(Duration::from_secs(300));  // 5 min reservations
let relay_behaviour = relay::client::Behaviour::new(relay_config);
```

#### Relay Server (Dedicated Nodes)
```rust
let relay_config = relay::server::Config::default()
    .with_max_reservations(1000)
    .with_max_circuits(5000);
let relay_behaviour = relay::server::Behaviour::new(relay_config);
```

#### AutoNAT
```rust
let autonat = autonat::Behaviour::new(local_peer_id, autonat::Config::default());
// Listen for AutoNAT reachability events
```

#### DCUTR (Direct Connection Upgrade Through Relay)
- Automatically attempts hole-punching via relay
- Upgrades relayed connections to direct when possible
- Enable with `dcutr` feature on both client and server

#### NAT Traversal Flow
```
1. AutoNAT detects NAT type (public, symmetric, restricted)
2. If behind NAT → use Relay for inbound connections
3. DCUTR attempts hole-punch for outbound
4. Identify exchanges observed addresses
5. Kademlia stores verified addresses in peerstore
```

---

### 6. chita-events — Event Sourcing Architecture

#### Core Types

```rust
// Event envelope with metadata
pub struct StoredEvent<E> {
    pub event_id: EventId,           // UUID v7 (time-ordered)
    pub aggregate_id: AggregateId,   // CommitId, RefName, etc.
    pub aggregate_type: AggregateType,
    pub sequence: u64,               // Per-aggregate sequence
    pub event_type: String,          // "CommitCreated", "RefUpdated"
    pub payload: E,                  // CBOR-serialized domain event
    pub metadata: EventMetadata,     // Causation, correlation, auth
    pub timestamp: DateTime<Utc>,
}

pub struct EventMetadata {
    pub causation_id: Option<EventId>,   // Event that caused this
    pub correlation_id: CorrelationId,   // Groups related events
    pub actor: Option<PeerId>,           // Who triggered it
    pub tags: Vec<String>,               // For filtering
}

// Domain events (examples)
pub enum RepositoryEvent {
    RepositoryInitialized { repo_id: RepoId, config: ChitaConfig },
    CommitCreated { commit_id: CommitId, tree_id: TreeId, parents: Vec<CommitId>, author: AuthorInfo },
    RefUpdated { ref_name: RefName, old_oid: Option<ObjectId>, new_oid: ObjectId },
    BranchCreated { branch: BranchName, target: CommitId },
    TagCreated { tag: TagName, target: ObjectId, tagger: AuthorInfo },
    ObjectStored { object_id: ObjectId, kind: ObjectKind, size: u64 },
    MergeCompleted { merge_commit: CommitId, parents: Vec<CommitId> },
    ConflictDetected { paths: Vec<String>, ours: CommitId, theirs: CommitId },
}
```

#### Event Store Trait
```rust
#[async_trait]
pub trait EventStore: Send + Sync {
    /// Append events for an aggregate (optimistic concurrency)
    async fn append(
        &self,
        aggregate_id: &AggregateId,
        expected_version: u64,
        events: Vec<StoredEvent<RepositoryEvent>>,
    ) -> Result<()>;

    /// Load events for aggregate (for replay)
    async fn load(&self, aggregate_id: &AggregateId) -> Result<Vec<StoredEvent<RepositoryEvent>>>;

    /// Load events from global sequence (for projections)
    async fn load_from(&self, from_sequence: u64, limit: usize) -> Result<Vec<StoredEvent<RepositoryEvent>>>;

    /// Subscribe to new events (for live projections)
    fn subscribe(&self) -> EventStream<RepositoryEvent>;
}
```

#### Projection Trait
```rust
#[async_trait]
pub trait Projection: Send + Sync {
    type State: Send + Sync + Clone;
    
    /// Unique projection name (for checkpointing)
    fn name(&self) -> &'static str;
    
    /// Apply event to projection state
    async fn apply(&self, state: &mut Self::State, event: &StoredEvent<RepositoryEvent>) -> Result<()>;
    
    /// Get current checkpoint (last processed sequence)
    async fn checkpoint(&self) -> Result<u64>;
    
    /// Update checkpoint
    async fn set_checkpoint(&self, sequence: u64) -> Result<()>;
    
    /// Rebuild from scratch
    async fn rebuild(&self, store: &dyn EventStore) -> Result<Self::State>;
}
```

#### Snapshot Strategy
```rust
pub struct Snapshot {
    pub aggregate_id: AggregateId,
    pub aggregate_type: AggregateType,
    pub version: u64,
    pub state: Vec<u8>,  // CBOR-serialized aggregate state
    pub timestamp: DateTime<Utc>,
}

#[async_trait]
pub trait SnapshotStore: Send + Sync {
    async fn save(&self, snapshot: Snapshot) -> Result<()>;
    async fn load(&self, aggregate_id: &AggregateId) -> Result<Option<Snapshot>>;
    async fn delete(&self, aggregate_id: &AggregateId) -> Result<()>;
}

// Policy: Snapshot every N events (e.g., 100) or time-based (e.g., hourly)
```

#### Integration with chita-storage
- Use existing `events` table for event log
- Add `snapshots` table for aggregate snapshots
- Add `projection_checkpoints` table for projection state
- Leverage SQLite transactions for atomic event + projection updates

---

### 7. CQRS Integration — Command/Query Separation

| Layer | Responsibility | Implementation |
|-------|----------------|----------------|
| **Commands** | Validate, produce events | `Repository` methods emit events via `EventStore` |
| **Event Store** | Persist, order, serve events | SQLite-backed, CBOR payloads |
| **Projections** | Build read models | Async, eventual consistency |
| **Queries** | Serve read models | Direct SQLite queries on projection tables |

#### Example: Commit Flow with Events
```rust
// In chita-repository
pub fn commit(&self, message: &str) -> Result<CommitId> {
    self.storage.transaction(|txn| async move {
        // 1. Build commit (existing logic)
        let commit_id = CommitBuilder::new(...).build()?;
        
        // 2. Emit event
        let event = RepositoryEvent::CommitCreated {
            commit_id,
            tree_id: commit.tree_id,
            parents: commit.parent_ids.clone(),
            author: commit.author.clone(),
        };
        txn.event_store().append(&repo_id, current_version, vec![event]).await?;
        
        // 3. Update HEAD ref
        txn.refs().update("HEAD", commit_id.0)?;
        
        Ok(commit_id)
    })
}
```

---

### 8. P2P + Event Sourcing Integration

#### GossipSub for Event Replication
```rust
// Publish new events to gossip topic
async fn replicate_event(store: &dyn EventStore, event: &StoredEvent<RepositoryEvent>) {
    let envelope = EventEnvelope::from(event);
    let data = envelope.to_cbor()?;
    gossipsub.publish(Topic::new("chita/events/v1"), data)?;
}

// Subscribe and apply remote events
async fn handle_gossip_event(data: &[u8]) {
    let envelope = EventEnvelope::from_cbor(data)?;
    let event = envelope.into_stored_event();
    event_store.append_remote(event).await?;  // Skip validation for gossip
}
```

#### Sync Protocol (Request/Response)
```
Peer A                    Peer B
  │                         │
  ├──── Want [oids] ──────►│
  │                         │
  │◄─── Have [oids] ───────┤
  │                         │
  ├──── Request {           │
  │   FetchObjects {       │
  │     want: [oids],      │
  │     have: [local_oids] │
  │   }                    │
  │───────────────────────►│
  │                         │
  │◄─── Response {          │
  │   Objects { objects }  │
  │ }                      │
```

---

### 9. Testing Strategy for P2P

| Approach | Tool | Use Case |
|----------|------|----------|
| **Unit** | `tokio::test` | Individual behaviour logic |
| **Integration** | `libp2p::swarm::test::SwarmTestHarness` | Multi-node in-process |
| **Simulation** | `libp2p::swarm::test::BehaviourTestHarness` | Deterministic network simulation |
| **Chaos** | `libp2p::swarm::test::ChaosSwarm` | Packet loss, latency, partitions |
| **End-to-end** | `testcontainers` + real libp2p nodes | Real network, Docker |
| **Property** | `proptest` | Invariant testing (event ordering, dedup) |

#### Test Infrastructure
```rust
// Test harness for N-node clusters
pub struct P2PTestCluster {
    nodes: Vec<Swarm<ChitaBehaviour>>,
    relay: Option<Swarm<RelayBehaviour>>,
}

impl P2PTestCluster {
    pub async fn new(n: usize) -> Self;
    pub async fn connect_all(&mut self) -> Result<()>;
    pub async fn partition(&mut self, groups: Vec<Vec<usize>>) -> Result<()>;
    pub async fn simulate_latency(&mut self, ms: u64) -> Result<()>;
}
```

---

## Recommendation

### chita-p2p: Layered Architecture (Approach C)
1. **Transport layer**: QUIC primary, TCP fallback, WebSocket/WebRTC feature-gated
2. **Behaviour layer**: Modular wrappers for Kademlia, GossipSub, Relay, AutoNAT, Identify, Ping
3. **Protocol layer**: Chita wire protocol (sync, fetch, push) + GossipSub topics
4. **Discovery layer**: Bootstrap peers, DNS seeds, mDNS
5. **Unified events**: Single `ChitaNetworkEvent` enum for all protocol events

### chita-events: Native Implementation on SQLite
1. **Event Store**: Append-only log in `events` table (CBOR payloads)
2. **Projections**: Trait-based, checkpointed in `projection_checkpoints` table
3. **Snapshots**: `snapshots` table, policy: every 100 events per aggregate
4. **CQRS**: Repository emits events; projections build read models (branch index, commit graph, etc.)

### Key Decisions Needed

| Decision | Options | Recommendation |
|----------|---------|----------------|
| **Event serialization** | CBOR (compact) vs JSON (debuggable) | CBOR primary, JSON for CLI/debug |
| **GossipSub authenticity** | Signed vs Author | Start with Author; Signed for public net |
| **Kademlia store** | Memory vs RocksDB | RocksDB for production (reuse chita-object-store) |
| **Relay strategy** | Client-only vs Client+Server | Client for all; dedicated relay servers |
| **WebRTC** | Enabled by default vs feature-gated | Feature-gated (`webrtc` feature) |
| **Event ordering** | Global sequence vs per-aggregate | Global sequence (simpler projections) |
| **Projection updates** | Sync (in transaction) vs Async | Sync for critical; Async for derived views |

---

## Risks

| Risk | Likelihood | Impact | Mitigation |
|------|------------|--------|------------|
| libp2p 0.54 API changes | Low | High | Pin version; integration tests |
| NAT traversal failures | High | Medium | Relay fallback; AutoNAT + DCUTR |
| GossipSub message loss | Medium | High | Duplicate cache; request/response sync as backup |
| Event store performance | Medium | Medium | Batch appends; async projections; snapshots |
| Projection consistency | Medium | High | Checkpointing; rebuild capability; idempotent apply |
| QUIC certificate management | Medium | Medium | Self-signed with trust-on-first-use; verify via Identity |
| WebRTC browser compatibility | Medium | Low | Feature-gated; test with WASM target |
| SQLite event table growth | Medium | Medium | Archival strategy; partitioning by time |
| Concurrent event append | Low | High | SQLite WAL + optimistic concurrency |

---

## Ready for Proposal

**Yes** — The exploration identifies clear architectural patterns, integration points with Phase 1 foundation, and key decisions. The next step is to create a formal proposal (`sdd-propose`) defining:

1. **Scope**: chita-p2p, chita-events, storage migrations, repository integration
2. **Approach**: Layered libp2p architecture + native event sourcing on SQLite
3. **Architecture decisions**: Transport stack, DHT config, GossipSub topics, event schema
4. **Rollback plan**: Feature flags for P2P; event store behind trait for easy disable

---

## Engram Persistence

**Topic Key**: `sdd/phase2/explore`
**Type**: `architecture`
**Project**: `chita`

---

*Generated by sdd-explore for Phase 2: P2P Networking & Event Sourcing*