# Proposal: NetBird Private Mesh MVP

## Intent

Ship CHITA's first usable private-network MVP quickly by using NetBird's WireGuard overlay and built-in relay capability. CHITA will not build or deploy its own public relay server.

## Scope

### In Scope
- Self-host the NetBird control plane and use NetBird peers, policies, and relay for private connectivity.
- Define the CHITA MVP topology and document enrollment, ACLs, and validation for two authorized peers.
- Build the `chita` CLI and add a transport-only `chita network connect` command over explicit private peers.
- Reuse existing CHITA identities for stable libp2p transport identity while keeping application authorization separate.

### Out of Scope
- Implementing, deploying, or exposing `nat-relay-server` or another CHITA relay/signaling service.
- Implementing King, Worker, CAS, external egress gateway, multi-organization isolation, or enterprise observability in this MVP.
- Treating NetBird as a replacement for CHITA's application protocol or identity authorization.

## Capabilities

### New Capabilities
- `private-mesh`: NetBird-based private connectivity and its MVP operational workflow.

### Modified Capabilities
- None. Existing core configuration already carries listen and bootstrap addresses; this change defines how the MVP uses them.

## Approach

Use a self-hosted NetBird control plane (Management, Signal, Relay, STUN, and Dashboard) as the network underlay. Enroll developer/compute peers, apply default-deny policies, and validate direct and NetBird-relayed connectivity. CHITA uses only explicitly configured private IP multiaddresses with TCP or QUIC; no public discovery or CHITA Circuit Relay is included. The CLI's network command verifies ping connectivity only and does not expose repository data.

## Affected Areas

| Area | Impact | Description |
|---|---|---|
| `openspec/changes/netbird-private-mesh-mvp/` | New | Proposal, delta spec, design, and implementation phases |
| `crates/chita-core/src/config.rs` | Reused | Existing listen/bootstrap fields carry NetBird overlay addresses |
| `crates/chita-p2p/` | Modified | Private TCP/QUIC transport, strict address validation, and ping behavior |
| `crates/chita-cli/src/handlers/network.rs` | New | Long-running connection check for configured private peers |
| `docs/` | Modified | MVP NetBird setup and validation |
| `nat-relay-server/` | Excluded | Existing standalone prototype is not built, deployed, or extended |

## Risks

| Risk | Likelihood | Mitigation |
|---|---|---|
| NetBird relay is mistaken for CHITA authorization | Medium | Keep CHITA peer identity checks and default-deny ACLs explicit |
| Windows build depends on unavailable GNU linker tools | High | Record toolchain prerequisites and validate the CLI with the repository's configured target |
| No repository data protocol or application authorization exists yet | High | Keep the CLI transport-only and do not claim repository synchronization or authorization |

## Rollback Plan

Revert the NetBird deployment/docs and any additive network configuration. Existing repository and identity commands remain independent. Do not remove or alter user-managed NetBird installations.

## Dependencies

- Self-hosted NetBird services and authorized peer enrollment.
- Rust toolchain plus the configured Windows GNU linker toolchain.

## Success Criteria

- [x] `cargo check -p chita-cli` succeeds on the supported Windows toolchain.
- [ ] Two enrolled peers communicate over the NetBird overlay, directly or via NetBird Relay.
- [x] No CHITA-owned relay server is needed or included in the MVP deployment.
- [x] CHITA P2P has no public bootstrap or CHITA Circuit Relay dependency in the MVP.
- [x] CLI supports a private-peer transport check using existing network configuration and CHITA identity.
