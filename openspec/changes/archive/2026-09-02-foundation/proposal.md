# Proposal: foundation — Phase 1 Core

## Change Metadata
- **Name**: foundation
- **Description**: Phase 1 Core — Repository model, identity, object store, CLI
- **Type**: feature (new functionality)
- **Priority**: critical (blocks all other phases)

---

## Intent

Chita's foundation crates (chita-core, chita-identity, chita-object-store, chita-repository, chita-protocol, chita-cli) currently exist as stubs with circular dependencies in chita-core. This change implements the **complete Phase 1 Core** per CHITA_SPEC_v1.1.md (§6, §7-11, §49-52, §98), delivering a working repository initialization, commit creation, object storage, identity management, and CLI. All subsequent phases (P2P, issues, PRs, pipelines, AI) depend on this foundation.

---

## Scope

### In Scope (Phase 1A — Core Types & Identity)
- [ ] **chita-core**: Zero-dependency core types (ObjectId, CommitId, TreeId, BlobId, Ref, Signature, Timestamp)
- [ ] **chita-core**: Traits: `ObjectStore`, `Repository`, `IdentityProvider`, `Signer`, `Verifier`
- [ ] **chita-identity**: Ed25519 keypair generation, DID derivation, keystore (encrypted at rest via age/argon2)
- [ ] **chita-identity**: Identity file format (`~/.chita/identities/<name>.key`), CLI key management commands
- [ ] **chita-protocol**: CBOR serialization (primary), MessagePack/JSON fallbacks, wire format v1

### In Scope (Phase 1B — Object Store & Repository)
- [ ] **chita-object-store**: `ObjectStore` trait + `FsObjectStore` (content-addressable, BLAKE3 IDs)
- [ ] **chita-object-store**: `RocksDbObjectStore` (optional, feature-gated), streaming write/read
- [ ] **chita-object-store**: Packfile format (v1): index + data, delta compression, CRC32C integrity
- [ ] **chita-repository**: `Repository` struct: open/init, config, refs (heads, tags, remotes)
- [ ] **chita-repository**: Commit creation: tree building, parent resolution, signing, object persistence
- [ ] **chita-repository**: Index (staging area): SQLite-backed, path → ObjectId mapping, status computation
- [ ] **chita-storage**: Storage abstraction layer (unifies object store + index + config)

### In Scope (Phase 1C — CLI Integration)
- [ ] **chita-cli**: Wire commands to implementations: `init`, `add`, `commit`, `status`, `log`, `show`
- [ ] **chita-cli**: Identity commands: `identity generate`, `identity list`, `identity use`
- [ ] **chita-cli**: Config: `chita config get/set`, global + repo-local
- [ ] **chita-cli**: Output formats: human (default), JSON (`--json`), machine-parseable

### Out of Scope
- P2P networking (chita-p2p) — Phase 2
- Event sourcing (chita-events) — Phase 2
- Issues, PRs, pipelines, AI, collaboration — Phases 3+
- Admin UI, HTTP API — Phases 4+
- RocksDB benchmarks/tuning — deferred to Phase 2

---

## Success Criteria

| Criterion | Measurable Target |
|-----------|-------------------|
| `chita init` creates valid repo | `.chita/` with config, refs, objects/, index.sqlite |
| `chita add .` + `chita commit -m "msg"` | Creates commit object, updates HEAD, signs with identity |
| `chita status` | Shows staged/unstaged/untracked correctly vs index |
| `chita log` | Displays commit history with signatures |
| Identity round-trip | Generate → save → load → sign → verify succeeds |
| Object store put/get | 10MB blob round-trip < 100ms (FS), < 50ms (RocksDB) |
| No circular deps | `cargo tree -p chita-core` shows zero internal deps |
| Test coverage | ≥ 80% on foundation crates (unit + property) |

---

## Architecture Decisions

| Decision | Rationale |
|----------|-----------|
| **chita-core: zero deps** | Breaks cycles; all crates depend on core, core depends on nothing internal. External deps only: `blake3`, `ed25519-dalek`, `serde`, `thiserror`, `chrono`, `uuid`. |
| **Serialization: CBOR primary** | Compact, schema-less, streaming-friendly; mandated by spec §49. MessagePack for P2P wire (§50), JSON for CLI/API. |
| **Object ID: BLAKE3** | Fast (1.5 GB/s), 256-bit, keyed mode for domain separation. Spec §7. |
| **Storage: FS default, RocksDB optional** | FS = zero-config, portable, inspectable. RocksDB = high-throughput, feature-gated (`rocksdb` feature). Spec §8-9. |
| **Index: SQLite (sqlx + rusqlite)** | ACID, embedded, supports migrations, full-text search ready. Spec §10. |
| **Identity: Ed25519 + keystore** | Dalek for signatures, age/argon2 for encrypted keystore. DID:key format. Spec §11. |
| **Packfile v1** | Git-compatible index + data, zstd compression, CRC32C. Enables `git fetch` interop later. |

---

## Risk Mitigation

| Risk | Likelihood | Mitigation |
|------|------------|------------|
| Circular dependency refactor breaks crates | High | 1. Extract traits to chita-core first. 2. Update dependents one at a time. 3. `cargo check` after each. |
| CBOR serialization edge cases (optionals, enums) | Medium | Property tests with proptest: round-trip all types, fuzz deserialization. |
| BLAKE3 domain separation collisions | Low | Use keyed hashing with domain tags: `blake3::Hasher::new_derive_key(b"chita/object/v1")`. |
| SQLite migration conflicts on schema change | Medium | sqlx migrations embedded, run on `Repository::open`. Versioned schema from day 1. |
| Keystore encryption UX (passphrase prompts) | Medium | Use `rpassword` for TTY, env var `CHITA_KEYSTORE_PASS` for CI, agent protocol for GUI. |
| CLI command wiring incomplete | Low | Command → handler → trait mapping table in design doc; test each command end-to-end. |

---

## Phase Breakdown

### Phase 1A — Core Types & Identity (Week 1-2)
**Acceptance**: `cargo test -p chita-core -p chita-identity -p chita-protocol` passes; identity generate/load/sign/verify works.

### Phase 1B — Object Store & Repository (Week 2-4)
**Acceptance**: `chita init` + `add` + `commit` + `status` + `log` functional end-to-end; object store benchmarks pass.

### Phase 1C — CLI Integration (Week 4-5)
**Acceptance**: All CLI commands wired, JSON output, config system, integration tests pass (`tests/cli_integration.rs`).

---

## Dependencies
- **None** — this is the foundation. All other phases depend on this.

---

## Estimated Effort
- **Phase 1A**: 2 weeks (1 dev)
- **Phase 1B**: 3 weeks (1-2 devs)
- **Phase 1C**: 1 week (1 dev)
- **Total**: ~6 weeks for single dev, ~4 weeks with 2 devs parallelizing 1A/1B.

---

## Rollback Plan
1. Revert Cargo.toml workspace member changes
2. Restore stub lib.rs files from git
3. Delete `openspec/changes/foundation/` folder
4. No database migrations to reverse (first run only)

---

## Capabilities

### New Capabilities
- `repository-init`: Initialize new repository with config, refs, object store
- `object-storage`: Content-addressable object put/get/has with BLAKE3 IDs
- `identity-management`: Ed25519 key generation, encrypted keystore, DID derivation
- `commit-creation`: Build trees, resolve parents, sign, persist commits
- `staging-area`: SQLite-backed index for add/status/diff
- `cli-core-commands`: init, add, commit, status, log, show, identity, config

### Modified Capabilities
- None (all foundation capabilities are new)

---

## Affected Areas

| Area | Impact | Description |
|------|--------|-------------|
| `crates/chita-core/src/` | New | Core types, traits, error types |
| `crates/chita-identity/src/` | New | Keypair, keystore, DID, CLI cmds |
| `crates/chita-protocol/src/` | New | CBOR/MessagePack/JSON codecs, wire v1 |
| `crates/chita-object-store/src/` | New | FsObjectStore, RocksDbObjectStore, packfile |
| `crates/chita-repository/src/` | New | Repository, Index, CommitBuilder, Config |
| `crates/chita-storage/src/` | New | Unified storage abstraction |
| `crates/chita-cli/src/` | Modified | Wire commands to implementations |
| `Cargo.toml` (workspace) | Modified | Feature flags, dependency updates |