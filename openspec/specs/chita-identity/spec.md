# Spec: chita-identity

## Overview

chita-identity manages Ed25519 cryptographic identities for Chita. It provides keypair generation, DID:key derivation (per W3C DID spec), encrypted keystore persistence using age/Argon2, PEM import/export, signing and verification operations, and CLI commands for identity lifecycle management. Identities are stored in ~/.chita/identities/<name>.key with encrypted private keys at rest.

## Requirements

### Functional

- REQ-ID-001: The system MUST generate Ed25519 keypairs using ed25519-dalek with cryptographically secure randomness (rand::rngs::OsRng).
- REQ-ID-002: The system MUST derive PeerId as DID:key format (did:key:z<base58btc-encoded-multikey>) from Ed25519 public key per W3C DID spec.
- REQ-ID-003: The system MUST provide PrivateKey struct with zeroize-on-drop semantics using zeroize crate.
- REQ-ID-004: The system MUST provide PublicKey struct with methods: to_did() -> PeerId, to_bytes() -> [u8;32], verify(sig, data) -> bool.
- REQ-ID-005: The system MUST provide Signature struct with algorithm, public_key, and signature bytes (compatible with chita-core).
- REQ-ID-006: The system MUST implement Keystore trait with methods: store(name, private_key, passphrase) -> Result<()>, load(name, passphrase) -> Result<PrivateKey>, delete(name) -> Result<()>, list() -> Vec<String>, exists(name) -> bool.
- REQ-ID-007: The system MUST implement FsKeystore storing identities at ~/.chita/identities/<name>.key with age encryption (X25519 + ChaCha20Poly1305) and Argon2id key derivation.
- REQ-ID-008: The system MUST support passphrase input via TTY (rpassword), environment variable CHITA_KEYSTORE_PASS, and agent protocol (future).
- REQ-ID-009: The system MUST provide sign(data, private_key) -> Signature and verify(data, signature, public_key) -> bool functions.
- REQ-ID-010: The system MUST support PEM import/export for interoperability: PrivateKey::from_pem(pem_str) and PrivateKey::to_pem() -> String.
- REQ-ID-011: The system MUST support age encryption/decryption for file-level encryption (age crate with Argon2).
- REQ-ID-012: The system MUST provide CLI commands: identity generate [--name NAME] [--passphrase PASS], identity list, identity use <name>, identity export <name> [--pem], identity import <file> [--name NAME], identity delete <name>.

### Non-Functional

- NFR-ID-001: PrivateKey MUST implement ZeroizeOnDrop — memory zeroed on drop.
- NFR-ID-002: Keystore encryption MUST use Argon2id with params: m=65536, t=3, p=4 (OWASP recommended).
- NFR-ID-003: age encryption MUST use X25519 + ChaCha20Poly1305 (age::Encryptor::with_user_passphrase).
- NFR-ID-004: Key generation MUST complete in <100ms on modern hardware.
- NFR-ID-005: Sign/verify operations MUST complete in <1ms for typical payloads (<64KB).
- NFR-ID-006: Keystore file permissions MUST be 0o600 (owner read/write only) on Unix.

## Scenarios (Given/When/Then)

### Scenario: Generate identity and persist to keystore
**Given** user runs `chita identity generate --name alice --passphrase "secret123"`
**When** command executes
**Then** ~/.chita/identities/alice.key created with 0o600 permissions
**And** file contains age-encrypted private key
**And** command outputs PeerId (did:key:z...)
**And** `chita identity list` shows "alice"

### Scenario: Load identity with correct passphrase
**Given** identity "alice" exists in keystore encrypted with passphrase "secret123"
**When** calling Keystore::load("alice", "secret123")
**Then** returns PrivateKey that can sign data
**And** PrivateKey::public_key() matches original public key

### Scenario: Load identity with wrong passphrase fails
**Given** identity "alice" exists encrypted with "secret123"
**When** calling Keystore::load("alice", "wrong")
**Then** returns IdentityError with "decryption failed" message
**And** no private key material leaked in error

### Scenario: Sign and verify round-trip
**Given** a PrivateKey and message "hello world"
**When** calling sign(message, &private_key) -> signature
**And** calling verify(message, &signature, &private_key.public_key())
**Then** verify returns true
**And** signature.algorithm() == Ed25519

### Scenario: Verify fails with wrong public key
**Given** signature from private_key_a, public_key_b (different keypair)
**When** calling verify(data, signature, public_key_b)
**Then** returns false

### Scenario: PEM import/export round-trip
**Given** a PrivateKey generated via Ed25519
**When** exporting to PEM via to_pem() and importing via from_pem()
**Then** imported key produces identical signatures
**And** imported key has same PeerId

### Scenario: Identity use sets default
**Given** identities "alice" and "bob" exist
**When** running `chita identity use bob`
**Then** ChitaConfig.identity.default_identity updated to "bob"
**And** subsequent commit operations use bob's key

### Scenario: Passphrase from environment variable
**Given** CHITA_KEYSTORE_PASS="envsecret" set
**When** running `chita identity generate --name ci-user` (no --passphrase)
**Then** keystore encrypted with "envsecret"
**And** no TTY prompt occurs

## Data Models

```rust
pub struct PrivateKey {
    inner: ed25519_dalek::SigningKey,  // ZeroizeOnDrop
}

pub struct PublicKey {
    inner: ed25519_dalek::VerifyingKey,  // 32 bytes
}

pub struct Signature {
    algorithm: SignatureAlgorithm,  // Ed25519
    public_key: [u8; 32],
    signature: [u8; 64],
}

pub struct Identity {
    name: String,
    peer_id: PeerId,           // did:key:z...
    public_key: PublicKey,
    created_at: DateTime<Utc>,
    last_used: Option<DateTime<Utc>>,
}

pub trait Keystore: Send + Sync {
    fn store(&self, name: &str, private_key: &PrivateKey, passphrase: &str) -> Result<()>;
    fn load(&self, name: &str, passphrase: &str) -> Result<PrivateKey>;
    fn delete(&self, name: &str) -> Result<()>;
    fn list(&self) -> Result<Vec<String>>;
    fn exists(&self, name: &str) -> bool;
}

pub struct FsKeystore {
    path: PathBuf,  // ~/.chita/identities/
}

impl FsKeystore {
    pub fn new(path: impl AsRef<Path>) -> Self;
    pub fn default() -> Result<Self>;
}
```

## API / Interface

```rust
// Key generation
pub fn generate_keypair() -> (PrivateKey, PublicKey);
pub fn generate_identity(name: &str, passphrase: Option<&str>) -> Result<Identity>;

// Signing
pub fn sign(data: &[u8], private_key: &PrivateKey) -> Result<Signature>;
pub fn verify(data: &[u8], signature: &Signature, public_key: &PublicKey) -> bool;

// PEM interop
impl PrivateKey {
    pub fn from_pem(pem: &str) -> Result<Self>;
    pub fn to_pem(&self) -> Result<String>;
    pub fn public_key(&self) -> PublicKey;
}

impl PublicKey {
    pub fn to_did(&self) -> PeerId;
    pub fn to_bytes(&self) -> [u8; 32];
    pub fn verify(&self, data: &[u8], sig: &Signature) -> bool;
}

// CLI Commands (clap structure)
pub mod cli {
    pub enum IdentityCommand {
        Generate { name: Option<String>, passphrase: Option<String> },
        List,
        Use { name: String },
        Export { name: String, pem: bool },
        Import { file: PathBuf, name: Option<String> },
        Delete { name: String },
    }
}
```

## Error Cases

| Error | Trigger | Handling |
|-------|---------|----------|
| IdentityError::NotFound | Keystore load/delete for non-existent name | Return NotFound, suggest `identity list` |
| IdentityError::DecryptionFailed | Wrong passphrase for age decryption | Return DecryptionFailed, do not leak key material |
| IdentityError::AlreadyExists | Generate with existing name | Return AlreadyExists, suggest different name or --force |
| IdentityError::InvalidPassphrase | Empty passphrase, or passphrase too weak | Return InvalidPassphrase with policy details |
| IdentityError::InvalidPem | PEM parse failure | Return InvalidPem with line/column |
| IdentityError::Io | Filesystem errors (perms, disk full) | Wrap in IdentityError::Io with path context |

## Acceptance Criteria

- [ ] REQ-ID-001 to REQ-ID-012: All types, traits, and CLI commands implemented
- [ ] NFR-ID-001: PrivateKey implements ZeroizeOnDrop (verified by memcheck test)
- [ ] NFR-ID-002: Argon2id params verified via test vector
- [ ] NFR-ID-003: age encryption uses X25519+ChaCha20Poly1305 (verified by decrypting with age CLI)
- [ ] NFR-ID-004: Key generation benchmark <100ms
- [ ] NFR-ID-005: Sign/verify benchmark <1ms for 64KB payload
- [ ] NFR-ID-006: Integration test verifies keystore file permissions 0o600
- [ ] CLI integration tests: all identity commands work end-to-end
- [ ] Property tests: sign/verify round-trip for random data up to 1MB
- [ ] PEM interop test: export/import produces identical keys