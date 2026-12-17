# Tasks: foundation — Phase 1 Core

## Phase 1A: Core Types & Identity (chita-core, chita-identity, chita-protocol)

### chita-core — Zero-Dependency Core Types & Traits

- [x] 1A.1.1 **RED** Write failing tests for ObjectId, CommitId, TreeId, BlobId, TagId domain separation (REQ-CORE-001,002, NFR-CORE-003) — `tests/ids_domain_separation.rs`
- [x] 1A.1.2 **GREEN** Implement `ids.rs`: ObjectId newtype, CommitId/TreeId/BlobId/TagId wrappers, keyed BLAKE3 with domain tags (b"chita/commit/v1", etc.)
- [x] 1A.1.3 **REFACTOR** Add `#[repr(transparent)]`, derive Copy/Clone/PartialEq/Eq/Hash/Ord, Serde impls for CBOR/MsgPack/JSON
- [x] 1A.1.4 **RED** Write failing tests for BranchName/RefName validation (REQ-CORE-004, NFR-CORE-002) — `tests/refs_validation.rs`
- [x] 1A.1.5 **GREEN** Implement `refs.rs`: BranchName (no ctrl, no "..", no leading/trailing ws), RefName (refs/(heads|tags|remotes)/...)
- [x] 1A.1.6 **RED** Write failing tests for Signature, AuthorInfo, ChitaError variants (REQ-CORE-005,006,007, NFR-CORE-004)
- [x] 1A.1.7 **GREEN** Implement `crypto.rs`: Signature (algo, pubkey, sig), AuthorInfo (name, email, timestamp, tz_offset)
- [x] 1A.1.8 **GREEN** Implement `error.rs`: ChitaError enum with 11 variants, `#[non_exhaustive]`, Error+Send+Sync+'static
- [x] 1A.1.9 **RED** Write failing tests for ChitaConfig TOML round-trip with defaults (REQ-CORE-012,013, NFR-CORE-002)
- [x] 1A.1.10 **GREEN** Implement `config.rs`: ChitaConfig with nested CoreConfig, StorageConfig, IdentityConfig, NetworkConfig, TOML serde
- [x] 1A.1.11 **RED** Write failing tests for ObjectStore, Storage, IdentityProvider, Signer, Verifier traits object safety (REQ-CORE-008-011, NFR-CORE-005)
- [x] 1A.1.12 **GREEN** Implement `traits/`: all 5 traits in separate files, Send+Sync+'static, object-safe where possible
- [x] 1A.1.13 **GREEN** Wire `lib.rs` re-exports, add `#[cfg(test)]` compile test for `fn _assert_object_safe(_: &dyn ObjectStore) {}`
- [x] 1A.1.14 **RED** Property tests: serialization round-trip CBOR/MsgPack/JSON for all types (NFR-CORE-002) — `tests/serialization_roundtrip.rs`
- [x] 1A.1.15 **RED** Property tests: BranchName/RefName validation rejects all invalid patterns (NFR-CORE-002) — `tests/refs_validation.rs`
- [x] 1A.1.16 **GREEN** Run `cargo test -p chita-core` — all pass, coverage ≥80%
- [x] 1A.1.17 **VERIFY** `cargo tree -p chita-core` shows ZERO chita-* internal deps (NFR-CORE-001)

### chita-identity — Ed25519 Keys, DID:key, Encrypted Keystore

- [x] 1A.2.1 **RED** Write failing tests for keypair generation, sign/verify round-trip (REQ-ID-001,009, NFR-ID-004,005) — `tests/keypair.rs`
- [x] 1A.2.2 **GREEN** Implement `keypair.rs`: PrivateKey (ZeroizeOnDrop, SigningKey), PublicKey (VerifyingKey), generate_keypair()
- [x] 1A.2.3 **RED** Write failing tests for DID:key derivation (REQ-ID-002, NFR-ID-001) — `tests/did_key.rs`
- [x] 1A.2.4 **GREEN** Implement `did.rs`: public_key_to_did (multicodec 0xED01 + base58btc), did_to_public_key
- [x] 1A.2.5 **RED** Write failing tests for FsKeystore store/load with passphrase (REQ-ID-006,007, NFR-ID-002,003,006) — `tests/keystore.rs`
- [x] 1A.2.6 **GREEN** Implement `keystore/fs.rs`: FsKeystore at ~/.chita/identities/, age encryption (X25519+ChaCha20Poly1305, Argon2id m=65536,t=3,p=4), 0o600 perms
- [x] 1A.2.7 **GREEN** Implement `keystore/age.rs`: encrypt/decrypt helpers using age crate
- [x] 1A.2.8 **RED** Write failing tests for PEM import/export round-trip (REQ-ID-010)
- [x] 1A.2.9 **GREEN** Implement `pem.rs`: PrivateKey::from_pem/to_pem (PKCS#8), validate Ed25519 only
- [x] 1A.2.10 **GREEN** Implement `identity.rs`: Identity struct (name, peer_id, public_key, created_at, last_used)
- [x] 1A.2.11 **GREEN** Implement `passphrase.rs`: resolve_passphrase (CLI flag > CHITA_KEYSTORE_PASS env > TTY rpassword)
- [x] 1A.2.12 **GREEN** Implement `error.rs`: IdentityError variants (NotFound, DecryptionFailed, AlreadyExists, InvalidPassphrase, InvalidPem, Io, NoHomeDir, PassphraseRequired)
- [x] 1A.2.13 **RED** Write failing CLI command tests for identity generate/list/use/export/import/delete (REQ-ID-012) — `tests/cli_identity.rs`
- [x] 1A.2.14 **GREEN** Implement `cli/`: generate.rs, list.rs, use.rs, export.rs, import.rs, delete.rs wiring to keystore
- [x] 1A.2.15 **RED** Property tests: sign/verify random data up to 1MB, DID round-trip, keystore encrypt/decrypt (NFR-ID-001,004,005)
- [x] 1A.2.16 **GREEN** Benchmarks: keygen <100ms, sign/verify 64KB <1ms, age encrypt 32B <50ms
- [x] 1A.2.17 **VERIFY** `cargo test -p chita-identity` passes, integration test: age CLI decrypts keystore file

### chita-protocol — CBOR/MessagePack/JSON Codecs, Wire Format v1

- [x] 1A.3.1 **RED** Write failing tests for Commit, Tree, Blob, Tag CBOR round-trip (REQ-PROTO-001-004, NFR-PROTO-001) — `tests/objects_roundtrip.rs`
- [x] 1A.3.2 **GREEN** Implement `objects/commit.rs`: Commit struct with tree_id, parent_ids, author, committer, message, signature
- [x] 1A.3.3 **GREEN** Implement `objects/tree.rs`: Tree with sorted entries, TreeEntry (mode, name, object_id), serialize_sorted_entries
- [x] 1A.3.4 **GREEN** Implement `objects/blob.rs`: Blob(Vec<u8>), `objects/tag.rs`: Tag with tag_type, tagger, message, signature
- [x] 1A.3.5 **GREEN** Implement `objects/mod.rs`: Object enum (Commit/Tree/Blob/Tag) with discriminant 0/1/2/3, kind()/id()
- [x] 1A.3.6 **RED** Write failing tests for FileMode, TagType enums (REQ-PROTO-005,006)
- [x] 1A.3.7 **GREEN** Implement `file_mode.rs` (Regular/Executable/Symlink/Directory/Submodule), `tag_type.rs` (Lightweight/Annotated)
- [x] 1A.3.8 **RED** Write failing tests for ProtocolMessage, RequestPayload, ResponsePayload MessagePack round-trip (REQ-PROTO-007-009, NFR-PROTO-004)
- [x] 1A.3.9 **GREEN** Implement `wire/`: Hello, Want, Have, Objects, Request, Response, RequestPayload, ResponsePayload
- [x] 1A.3.10 **RED** Write failing tests for Serialize/Deserialize traits: to_cbor/from_cbor deterministic, to_msgpack, to_json with hex ObjectIds (REQ-PROTO-010-015, NFR-PROTO-001,003,005)
- [x] 1A.3.11 **GREEN** Implement `codecs/cbor.rs`: deterministic_config (no indefinite lengths, sorted keys, canonical ints), to_cbor/from_cbor
- [x] 1A.3.12 **GREEN** Implement `codecs/msgpack.rs`: struct format (with_struct_map), to_msgpack/from_msgpack
- [x] 1A.3.13 **GREEN** Implement `codecs/json.rs`: serialize_object_id_hex/deserialize_object_id_hex for all ObjectId fields
- [x] 1A.3.14 **GREEN** Implement `codecs/mod.rs`: blanket Serialize/Deserialize impls for all serde types
- [x] 1A.3.15 **RED** Property tests: CBOR deterministic (1000 runs identical), round-trip all formats, Tree entries sorted, root commit validation (NFR-PROTO-001-004)
- [x] 1A.3.16 **RED** Fuzz tests: malformed CBOR/MessagePack/JSON deserialization no panic
- [x] 1A.3.17 **GREEN** Benchmarks: Commit CBOR <50μs, Tree 1000 entries <1ms, ProtocolMessage MsgPack <20μs
- [x] 1A.3.18 **VERIFY** `cargo test -p chita-protocol` passes, golden files for deterministic CBOR output

## Phase 1B: Object Store & Repository (chita-object-store, chita-repository, chita-storage)

### chita-object-store — FsObjectStore, RocksDbObjectStore, Packfile v1

- [x] 1B.1.1 **RED** Write failing tests for compute_object_id domain separation (REQ-OBJ-004, NFR-OBJ-001) — `tests/object_id.rs`
- [x] 1B.1.2 **GREEN** Implement `object_id.rs`: compute_object_id (keyed BLAKE3 per kind), encode/decode_loose_object (kind size\0 + data)
- [x] 1B.1.3 **RED** Write failing tests for FsObjectStore put/get/has/delete/list (REQ-OBJ-001,002, NFR-OBJ-001,007,008) — `tests/fs_object_store.rs`
- [x] 1B.1.4 **GREEN** Implement `fs/layout.rs`: object_path (kind/ab/cdef...), ensure_parent_dirs
- [x] 1B.1.5 **GREEN** Implement `fs/atomic.rs`: atomic_write (temp + rename via tempfile), atomic_write_streaming
- [x] 1B.1.6 **GREEN** Implement `fs/mod.rs`: FsObjectStore with ObjectStore trait impl, sharded dirs, atomic writes
- [x] 1B.1.7 **RED** Write failing tests for RocksDbObjectStore (feature-gated) put/get/has/delete/list (REQ-OBJ-003, NFR-OBJ-002,008) — `tests/rocksdb_object_store.rs`
- [x] 1B.1.8 **GREEN** Implement `rocksdb/mod.rs`: RocksDbObjectStore with 4 column families, feature = "rocksdb"
- [x] 1B.1.9 **RED** Write failing tests for PackfileWriter/Reader v1: add_object, finish, verify_integrity, get_object, list_objects (REQ-OBJ-005-009, NFR-OBJ-003,004,005,006)
- [x] 1B.1.10 **GREEN** Implement `packfile/header.rs`: PackfileHeader (magic CHIT, version 1, count, offsets)
- [x] 1B.1.11 **GREEN** Implement `packfile/index.rs`: PackfileIndexEntry (id, offset, size, crc32c, flags, base_id)
- [x] 1B.1.12 **GREEN** Implement `packfile/trailer.rs`: PackfileTrailer (crc32c of file)
- [x] 1B.1.13 **GREEN** Implement `packfile/writer.rs`: PackfileWriter with streaming, delta compression (zstd dict), finish writes header+data+index+trailer
- [x] 1B.1.14 **GREEN** Implement `packfile/reader.rs`: PackfileReader with seek, verify_integrity (trailer + per-object CRC32C), get_object (delta apply)
- [x] 1B.1.15 **GREEN** Implement `crc32c.rs`: hardware-accelerated CRC32C (crc32c crate), incremental Crc32cHasher
- [x] 1B.1.16 **GREEN** Implement `packfile/delta.rs`: compute_delta (zstd with base as dict), apply_delta
- [x] 1B.1.17 **RED** Property tests: FS/RocksDB round-trip, ObjectId deterministic, packfile round-trip N objects, delta compression benefit, single-bit corruption detection
- [x] 1B.1.18 **GREEN** Benchmarks: FS 10MB <100ms, RocksDB 10MB <50ms, packfile 1000 objs <500ms, CRC32C 10MB <5ms
- [x] 1B.1.19 **VERIFY** `cargo test -p chita-object-store` passes (with/without rocksdb feature), atomic write crash test

### chita-storage — SQLite Index, Config, Transactions, Migrations

- [x] 1B.2.1 **RED** Write failing tests for SQLite pool creation with WAL mode, pragmas (REQ-STOR-003,004, NFR-STOR-001) — `tests/pool.rs`
- [x] 1B.2.2 **GREEN** Implement `pool.rs`: SqlitePool with connection string, PRAGMA journal_mode=WAL, synchronous=NORMAL, busy_timeout=5000, foreign_keys=ON
- [x] 1B.2.3 **RED** Write failing tests for embedded migrations run on open (REQ-STOR-002, NFR-STOR-002) — `tests/migrations.rs`
- [x] 1B.2.4 **GREEN** Implement `migrations/001_initial.sql`: schema_version, refs, object_index, config, events tables with indexes
- [x] 1B.2.5 **GREEN** Implement `migrations/mod.rs`: MIGRATIONS array, run_migrations with version tracking
- [x] 1B.2.6 **RED** Write failing tests for SqliteIndex add/remove/get/list/clear/status (REQ-STOR-006-009, NFR-STOR-003,004,005) — `tests/index.rs`
- [x] 1B.2.7 **GREEN** Implement `index.rs`: SqliteIndex with index_entries table (path PK, object_id, mode, stage, updated_at), parameterized queries
- [x] 1B.2.8 **RED** Write failing tests for Transaction abstraction: object_store, index, config access, commit/rollback (REQ-STOR-005)
- [x] 1B.2.9 **GREEN** Implement `transaction.rs`: SqliteTransaction wrapping sqlx::Transaction, provides object_store, index, config
- [x] 1B.2.10 **RED** Write failing tests for FsStorage create/open, transaction atomicity (REQ-STOR-010,011)
- [x] 1B.2.11 **GREEN** Implement `storage.rs`: FsStorage combining FsObjectStore, SqlitePool, SqliteIndex, ChitaConfig, Storage trait impl
- [x] 1B.2.12 **GREEN** Implement `config.rs`: load_config_from_db, save_config_to_db (key-value with scope)
- [x] 1B.2.13 **GREEN** Implement `repository_trait.rs`: Repository trait (init, open, path, config, storage)
- [x] 1B.2.14 **GREEN** Implement `error.rs`: StorageError (MigrationFailed, DatabaseLocked, ConstraintViolation, Io, ConfigNotFound, Sql)
- [x] 1B.2.15 **RED** Property tests: transaction atomicity under random failure injection, migration idempotency, concurrent read/write WAL
- [x] 1B.2.16 **GREEN** Benchmarks: pool+migrate <100ms, index add/remove 10k <10ms, status 10k <500ms, txn 100 ops <50ms
- [x] 1B.2.17 **VERIFY** `cargo test -p chita-storage` passes, SQL injection fuzz test (all parameterized)

### chita-repository — Repository Operations, Commit, Branch, Merge, Diff, Log

- [x] 1B.3.1 **RED** Write failing tests for Repository::init/open, head_commit (REQ-REPO-001,002) — `tests/repository_init.rs`
- [x] 1B.3.2 **GREEN** Implement `repository.rs`: Repository struct (path, config, storage: Arc<dyn Storage>, identity: Arc<dyn IdentityProvider>), init (creates .chita/, HEAD→refs/heads/main unborn), open (migrations)
- [x] 1B.3.3 **RED** Write failing tests for CommitBuilder: tree_id, parents, author, committer, message, sign, build (REQ-REPO-006)
- [x] 1B.3.4 **GREEN** Implement `commit_builder.rs`: CommitBuilder pattern, builds Commit via chita-protocol, signs via IdentityProvider, persists via ObjectStore
- [x] 1B.3.5 **RED** Write failing tests for RefManager: create_branch, delete_branch, list_branches, update_head, checkout (REQ-REPO-007-010)
- [x] 1B.3.6 **GREEN** Implement `refs.rs`: RefManager with Transaction, symbolic refs (HEAD), safety checks (current branch, unborn)
- [x] 1B.3.7 **RED** Write failing tests for status: staged/unstaged/untracked three-way comparison (REQ-REPO-003, NFR-REPO-002)
- [x] 1B.3.8 **GREEN** Implement `status.rs`: compute_status (index vs HEAD tree vs worktree), WorktreeScanner for file hashes
- [x] 1B.3.9 **RED** Write failing tests for add/remove: blob creation, index update, recursive dir add (REQ-REPO-004,005, NFR-REPO-003)
- [x] 1B.3.10 **GREEN** Implement `add_remove.rs`: add_paths (WalkDir, compute BlobId, object_store.put, index.add), remove_paths
- [x] 1B.3.10 **RED** Write failing tests for checkout: update worktree, index, HEAD (REQ-REPO-010)
- [x] 1B.3.11 **GREEN** Implement `checkout.rs`: checkout ref (branch/tag/commit), update files, index, HEAD (symbolic vs detached)
- [x] 1B.3.12 **RED** Write failing tests for log: reverse chronological, filters (limit, since, until, author, path, grep) (REQ-REPO-011)
- [x] 1B.3.13 **GREEN** Implement `log.rs`: LogWalker with queue, visited set, filter application, parent traversal
- [x] 1B.3.14 **RED** Write failing tests for diff: Myers O(ND) algorithm, commit-to-commit, index-to-worktree (REQ-REPO-012, NFR-REPO-005)
- [x] 1B.3.15 **GREEN** Implement `diff.rs`: diff_lines (Myers), diff_trees (load blobs, diff lines, build hunks), DiffOptions
- [x] 1B.3.16 **RED** Write failing tests for merge: fast-forward, recursive three-way, conflict detection, merge_abort, merge_continue (REQ-REPO-013-018, NFR-REPO-006,007)
- [x] 1B.3.17 **GREEN** Implement `merge.rs`: MergeEngine, is_ancestor, find_merge_base, three_way_merge (all 11 cases), write_conflicts (<<<<<<< markers), update_index_conflicts (stage=2)
- [x] 1B.3.18 **GREEN** Implement `tree_builder.rs`: TreeBuilder from index entries, sort by name, structural sharing
- [x] 1B.3.19 **GREEN** Implement `revision.rs`: Treeish enum (Commit, Branch, Tag, Head, Index, Worktree), RevSpec parsing
- [x] 1B.3.20 **GREEN** Implement `error.rs`: RepositoryError variants (NotFound, AlreadyExists, InvalidRef, UnbornBranch, NotOnBranch, UncommittedChanges, Conflict, NothingToCommit, MergeInProgress, NoMergeInProgress, CannotDeleteCurrentBranch, InvalidRevision)
- [x] 1B.3.21 **RED** Property tests: add/status round-trip, commit signatures verify, merge fast-forward, transactionality (fail mid-op → rollback)
- [x] 1B.3.22 **GREEN** Benchmarks: init <500ms, status 10k <500ms, add 1000 <2s, commit <1s, diff typical <100ms
- [x] 1B.3.23 **VERIFY** Integration tests: lifecycle (init→add→commit→branch→checkout→merge FF), merge conflicts (diverge→merge→conflict→resolve→continue), log filters, diff scenarios

## Phase 1C: CLI Integration (chita-cli)

### chita-cli — Command Wiring, Output Formats, Config, Completion

- [x] 1C.1.1 **RED** Write failing tests for CLI parsing: all commands, global flags (--json, --porcelain, --no-color, --repo, --config) — `tests/cli_parse.rs`
- [x] 1C.1.2 **GREEN** Implement `cli.rs`: Cli, Command, all Args structs (InitArgs, AddArgs, CommitArgs, StatusArgs, LogArgs, ShowArgs, IdentityCommand, ConfigCommand, CompletionArgs)
- [x] 1C.1.3 **RED** Write failing tests for main entry point, signal handler, exit codes (NFR-CLI-006,007) — `tests/cli_main.rs`
- [x] 1C.1.4 **GREEN** Implement `main.rs`: tokio::main, setup_signal_handler (ctrlc, cleanup, exit 130), parse, dispatch, format output, exit codes
- [x] 1C.1.5 **RED** Write failing tests for repository discovery (REQ-CLI-017) — `tests/repo_discovery.rs`
- [x] 1C.1.6 **GREEN** Implement `config_loader.rs`: discover_repo (walk up to .chita/), load_config (defaults ⊕ global ⊕ local ⊕ explicit ⊕ CLI flags)
- [x] 1C.1.7 **RED** Write failing tests for passphrase resolution priority (REQ-CLI-018)
- [x] 1C.1.8 **GREEN** Implement `passphrase.rs`: resolve_passphrase (CLI flag > CHITA_KEYSTORE_PASS > TTY rpassword)
- [x] 1C.1.9 **RED** Write failing tests for output formatting: Human (colored, tables), JSON (RFC 8259, consistent ordering), Porcelain (stable) (REQ-CLI-015, NFR-CLI-002,003,004)
- [x] 1C.1.10 **GREEN** Implement `output/mod.rs`: OutputFormat enum, format_output dispatch
- [x] 1C.1.11 **GREEN** Implement `output/human.rs`: format_status_human (comfy_table, colored), format_log_human (oneline/graph), format_show_human
- [x] 1C.1.12 **GREEN** Implement `output/json.rs`: serde_json::to_string_pretty for all output structs
- [x] 1C.1.13 **GREEN** Implement `output/porcelain.rs`: format_status_porcelain (A/M/D/R/C/?? + path), format_log_porcelain
- [x] 1C.1.14 **RED** Write failing tests for each command handler wiring to Repository/IdentityProvider (REQ-CLI-001-020) — `tests/cli_integration.rs`
- [x] 1C.1.15 **GREEN** Implement `handlers/init.rs`: cmd_init → Repository::init, output message
- [x] 1C.1.16 **GREEN** Implement `handlers/add.rs`: cmd_add → Repository::add
- [x] 1C.1.17 **GREEN** Implement `handlers/commit.rs`: cmd_commit → Repository::commit, passphrase resolution, sign
- [x] 1C.1.18 **GREEN** Implement `handlers/status.rs`: cmd_status → Repository::status, format output
- [x] 1C.1.19 **GREEN** Implement `handlers/log.rs`: cmd_log → Repository::log, filters, format output
- [x] 1C.1.20 **GREEN** Implement `handlers/show.rs`: cmd_show → Repository::show_commit / tree / blob, parse revision:path
- [x] 1C.1.21 **GREEN** Implement `handlers/identity.rs`: cmd_identity (generate/list/use/export/import/delete) → FsKeystore, config
- [x] 1C.1.22 **GREEN** Implement `handlers/config.rs`: cmd_config (get/set) → config_loader, validate keys against ChitaConfig schema
- [x] 1C.1.23 **GREEN** Implement `handlers/completion.rs`: cmd_completion → clap generate for bash/zsh/fish/powershell/elvish
- [x] 1C.1.24 **GREEN** Implement `error.rs`: CliError with exit_code() mapping (127=not repo, 2=usage, 1=error, 130=SIGINT)
- [x] 1C.1.25 **RED** Integration tests: init→add→commit→status→log→show round-trip, identity generate→list→use→commit signs, config get/set global/local precedence, JSON/porcelain output parsing stability
- [x] 1C.1.26 **RED** Property test: porcelain round-trip (format → parse → equal)
- [x] 1C.1.27 **GREEN** Benchmarks: cold startup <200ms, warm <50ms (hyperfine)
- [x] 1C.1.28 **VERIFY** `cargo test -p chita-cli` passes, shell completion scripts load without errors

## Cross-Crate Integration Tasks

- [x] 2.1 **INTEGRATION** Wire chita-repository to use chita-storage FsStorage, chita-identity FsKeystore, chita-protocol Commit/Tree
- [x] 2.2 **INTEGRATION** Wire chita-cli handlers to use chita-repository Repository, chita-identity FsKeystore, chita-storage FsStorage
- [x] 2.3 **INTEGRATION** End-to-end test: `chita init` → `chita add .` → `chita commit -m "msg"` → `chita status` → `chita log` → `chita show HEAD` (Success Criteria: all 6)
- [x] 2.4 **INTEGRATION** End-to-end test: `chita identity generate --name test --passphrase "pass"` → `chita identity list` → `chita identity use test` → `chita commit` signs with identity
- [x] 2.5 **INTEGRATION** End-to-end test: `chita config set user.name "Alice" --global` → `chita config get user.name --global` → `chita config set core.editor "vim" --local` → verify precedence
- [x] 2.6 **INTEGRATION** Test JSON output for all commands: `chita log --json`, `chita status --json`, `chita show HEAD --json` valid RFC 8259
- [x] 2.7 **INTEGRATION** Test porcelain output stability: `chita status --porcelain` format matches documented spec
- [x] 2.8 **INTEGRATION** Verify no circular deps: `cargo tree -p chita-core` (zero), `cargo tree -p chita-identity` (only core), `cargo tree -p chita-protocol` (only core), `cargo tree -p chita-object-store` (core), `cargo tree -p chita-storage` (core, object-store), `cargo tree -p chita-repository` (core, identity, protocol, object-store, storage), `cargo tree -p chita-cli` (all)
- [x] 2.9 **INTEGRATION** Workspace test: `cargo test --workspace` passes, coverage ≥80% on foundation crates
- [x] 2.10 **VERIFY** All success criteria from proposal met:
  - `chita init` creates valid repo with .chita/{config,refs,objects/,index.sqlite}
  - `chita add .` + `chita commit -m "msg"` creates commit, updates HEAD, signs
  - `chita status` shows staged/unstaged/untracked correctly
  - `chita log` displays history with signatures
  - Identity round-trip: generate→save→load→sign→verify succeeds
  - Object store put/get 10MB <100ms (FS), <50ms (RocksDB)
  - No circular deps
  - Test coverage ≥80%