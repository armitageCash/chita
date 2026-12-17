# Tasks: NetBird Private Mesh MVP

## Phase 1: CLI Build Baseline

- [x] 1.1 Configure the Windows GNU toolchain (`gcc.exe` available on `PATH`, `CC_x86_64_pc_windows_gnu` set) and pass `cargo check -p chita-cli`.
- [x] 1.2 Repair the CLI/repository source issues exposed by compilation and add focused coverage for object ID consistency and blob display.
- [x] 1.3 Pass `cargo test -p chita-cli` (116 tests) and record the Windows GNU prerequisite for builds.

## Phase 2: NetBird Network Foundation

- [x] 2.1 Create `docs/netbird-private-mesh.md` with the self-hosted control-plane boundary, peer enrollment, and default-deny policy.
- [x] 2.2 Document a two-peer connectivity check that verifies direct or NetBird Relay paths without deploying `nat-relay-server`.
- [x] 2.3 Link the runbook from `README.md`; state that NetBird network membership does not authorize CHITA application access.

## Phase 3: CHITA P2P Integration

- [x] 3.1 Implement `chita-p2p` with TCP+Noise+Yamux and QUIC, validating private IP listen/bootstrap addresses.
- [x] 3.2 Test private address acceptance, public/DNS/Circuit Relay rejection, and empty-bootstrap no-fallback behavior.
- [x] 3.3 Add `chita network connect`, using repository peer config and the selected CHITA identity; report connection and ping events.

### Phase 3 TDD Evidence

| Task | Safety net | RED | GREEN | Triangulate | Refactor |
|---|---|---|---|---|---|
| 3.1 | No P2P tests; crate was an invalid stub outside workspace | Address tests failed because config types were absent; swarm tests failed because `PrivateMesh` was absent | `cargo test -p chita-p2p`: 10 passed | Private IPv4/IPv6, public/DNS/Circuit Relay rejection, identity selection, no listener without peers | Reduced libp2p features to the transports/behaviors used; no relay, DHT, GossipSub, or AutoNAT dependencies |
| 3.2 | Same initial absent tests | Empty/public/Circuit Relay cases failed before policy implementation; DNS regression case added after validation was in place | `cargo test -p chita-p2p`: 10 passed | Empty bootstrap errors before listener creation; public and DNS peers rejected | Reused `PrivateMeshConfig` validation for listen and bootstrap values |
| 3.3 | Existing CLI parser/handler tests | New command parser and no-bootstrap integration test failed to compile before command wiring | `cargo test -p chita-cli`: 116 passed | No-bootstrap CLI path fails before identity prompt; transport key matches CHITA public key | Isolated private-network handler and zeroized copied key material |

## Phase 4: MVP Acceptance

- [ ] 4.1 Validate the identity-rejection scenario in `specs/private-mesh/spec.md` once an application data protocol exists; current transport only supports ping.
- [x] 4.2 Pass `cargo build -p chita-cli`, `cargo check -p chita-cli`, `cargo test --workspace`, and verify CLI help/version launch on Windows.
- [ ] 4.3 Validate two enrolled devices connect directly or through NetBird Relay; record any deployment-only prerequisites.

## Deferred Beyond MVP

- King/Worker orchestration, CAS/registry distribution, controlled egress, multi-organization isolation, high availability, and observability.
- Implementing, deploying, or extending `nat-relay-server`; NetBird provides relay functionality.

## Current Status

The CLI and private transport build: `cargo build -p chita-cli` and `cargo check -p chita-cli` pass; CLI `--help` and `--version` exit successfully. The full workspace suite passes (487 tests; zero failures), including 117 CLI, 10 P2P, and 36 repository tests. The object-ID domain hashing is unified across core, storage, and protocol. Windows GNU builds require MinGW `gcc.exe` on `PATH` and `CC_x86_64_pc_windows_gnu` pointing to it. The P2P dependency tree excludes Circuit Relay, Kademlia, GossipSub, and AutoNAT. `chita network connect` is a ping-only transport check; live two-device NetBird acceptance still requires two enrolled devices, and application-level identity rejection remains pending until an application data protocol exists.
