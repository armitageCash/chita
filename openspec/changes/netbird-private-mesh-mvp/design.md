# Design: NetBird Private Mesh MVP

## Technical Approach

Use the existing NetBird self-hosted control plane as CHITA's L3 overlay and fallback relay. `chita-p2p` builds a TCP+Noise+Yamux and QUIC swarm, validates private IP multiaddresses, and dials only explicit bootstrap peers. The CLI's `network connect` command uses the selected CHITA Ed25519 key for stable libp2p transport identity and reports ping connectivity. No CHITA relay, public discovery, or repository data protocol is included; application-level identity authorization remains separate and must precede data exchange.

## Architecture Decisions

| Decision | Choice | Alternatives | Rationale |
|---|---|---|---|
| Network relay | NetBird Relay | Implement/host `nat-relay-server` or CHITA Circuit Relay | Reuses the overlay's encrypted peer connectivity and avoids a new public service |
| Control plane | Self-hosted NetBird | NetBird Cloud | Required by user's choice and original enterprise/private-network intent |
| Deployment assets | Operator runbook referencing NetBird's supported deployment | Maintain a CHITA-owned compose fork | Reduces version drift and avoids handling control-plane secrets in this repo |
| P2P boundary | NetBird supplies L3 reachability; the CLI connects only configured peers and reports pings | Treat NetBird membership as application authorization | Network membership alone must not grant repository access |
| Transport identity | Reuse the selected CHITA Ed25519 key as the stable libp2p key | Generate a transient key for each connection | Keeps peer transport identity stable; this alone does not authorize application requests |
| Discovery | Explicit private IP multiaddresses only; no bootstrap list means unavailable | Public DHT, DNS, mDNS, or Circuit Relay | Predictable private MVP with no public fallback |
| MVP implementation order | Compile CLI, document NetBird workflow, add private transport and CLI connect command | Build all King/Worker/Storage services now | Delivers a verifiable connection check without claiming repository synchronization |

## Data Flow

    Developer / Worker
        ├── NetBird client ──→ Self-hosted Management + Signal
        │                         └──→ NetBird Relay when direct path fails
        └── CHITA peer ──────→ Private NetBird address ──→ CHITA identity check

NetBird establishes the private network path. CHITA protocols and peer identity checks operate above it. Public CHITA bootstrap and CHITA-owned relay are not used.

## File Changes

| File | Action | Description |
|---|---|---|
| `openspec/changes/netbird-private-mesh-mvp/` | Create | Change contract and implementation phases |
| `docs/netbird-private-mesh.md` | Create | Self-hosted setup boundary, peer enrollment, default-deny policy, and two-peer validation runbook |
| `README.md` | Modify | Link the MVP runbook from the project overview |
| `crates/chita-cli/src/cli.rs` and `handlers/network.rs` | Modify | Add `network connect`, using configured private peers and selected identity |
| `crates/chita-p2p/src/` | Modify | Build private TCP/QUIC transport, address validation, and ping behavior |
| `Cargo.toml` | Modify | Include `chita-p2p` in the workspace with only required non-relay libp2p features |
| `nat-relay-server/` | No change | Keep the standalone prototype out of the workspace and MVP deployment |

## Interfaces / Contracts

`chita network connect` uses existing `network.listen_addr` and `network.bootstrap_peers` from `.chita/config.toml`; no new configuration key is needed. Values must be private IP multiaddresses using TCP or UDP+QUIC v1. The selected CHITA identity is reused as the libp2p key. An empty private bootstrap list MUST fail before opening a listener or prompting for identity credentials. The command only supports ping and MUST NOT imply repository access.

## Testing Strategy

| Layer | What to Test | Approach |
|---|---|---|
| Build | CLI package compiles for the configured Windows GNU target | `cargo check -p chita-cli` with the configured linker toolchain |
| Unit | Private address policy, no fallback, swarm identity, and CLI command/config wiring | `cargo test -p chita-p2p` and focused `chita-cli` tests |
| Network acceptance | Authorized peers connect directly or via NetBird Relay | Runbook validation on two enrolled devices; requires deployed NetBird services |
| Application authorization | An enrolled but untrusted CHITA identity is rejected before repository data access | Blocked until a repository data protocol exists; transport ping is not authorization |

## Migration / Rollout

No repository data migration. Deploy NetBird separately, enroll test peers, apply default-deny rules, and validate before pointing CHITA peers at overlay addresses. Roll back by removing the NetBird peer configuration; repository operations remain local and unaffected.

## Open Questions

- [ ] Choose and publish the exact private address range and DNS suffix for the first deployment.
- [ ] Confirm which two devices/hosts are available for live relay-path acceptance testing.

