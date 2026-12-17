# Technical Design: chita-identity

## Overview

chita-identity manages Ed25519 cryptographic identities for Chita. It provides keypair generation, DID:key derivation (per W3C DID spec), encrypted keystore persistence using age/Argon2, PEM import/export, signing and verification operations, and CLI commands for identity lifecycle management. Identities are stored in `~/.chita/identities/<name>.key` with encrypted private keys at rest.

## Architecture

### Design Principles

1. **Zeroize on Drop**: PrivateKey implements `ZeroizeOnDrop` — memory zeroed immediately on drop, preventing key material leakage in memory dumps.
2. **Encrypted at Rest**: Keystore uses age encryption (X25519 + ChaCha20Poly1305) with Argon2id key derivation — private keys never stored in plaintext.
3. **DID:key Standard**: PeerId uses W3C DID:key format (`did:key:z<base58btc-multikey>`) for interoperability.
4. **Multiple Passphrase Sources**: TTY prompt (rpassword), environment variable (`CHITA_KEYSTORE_PASS`), CLI flag — priority order for automation/CI.
5. **PEM Interoperability**: Import/export via standard PEM format for integration with other tools.

### Key Architectural Decisions

| Decision | Rationale |
|----------|-----------|
| `ed25519-dalek` for signatures | Pure Rust, constant-time, well-audited, supports `SigningKey`/`VerifyingKey` with Zeroize |
| `age` crate for keystore encryption | Modern, simple API, X25519+ChaCha20Poly1305, Argon2id KDF built-in |
| Argon2id params: m=65536, t=3, p=4 | OWASP recommended (2023); ~64MB memory, 3 iterations, 4 lanes — balances security/performance |
| File permissions 0o600 on Unix | Prevents other users from reading keystore files |
| FsKeystore as default implementation | Simple, portable, inspectable; no external dependencies |
| Keystore trait for extensibility | Allows future backends (Hardware Security Module, cloud KMS) |

### Module Structure

```
chita-identity/
├── src/
│   ├── lib.rs              // Re-exports, crate root
│   ├── keypair.rs          // PrivateKey, PublicKey, generate_keypair()
│   ├── did.rs              // PeerId derivation (DID:key format)
│   ├── signature.rs        // Signature struct, sign(), verify()
│   ├── keystore/
│   │   ├── mod.rs          // Keystore trait, FsKeystore
│   │   ├── fs.rs           // Filesystem keystore implementation
│   │   └── age.rs          // Age encryption/decryption helpers
│   ├── pem.rs              // PEM import/export
│   ├── identity.rs         // Identity struct (name, peer_id, public_key, timestamps)
│   ├── passphrase.rs       // Passphrase resolution (TTY, env, flag)
│   ├── error.rs            // IdentityError enum
│   └── cli/
│       ├── mod.rs          // CLI command handlers
│       ├── generate.rs     // identity generate
│       ├── list.rs         // identity list
│       ├── use.rs          // identity use
│       ├── export.rs       // identity export
│       ├── import.rs       // identity import
│       └── delete.rs       // identity delete
```

### File Organization Details

#### `keypair.rs` — Keypair Generation

```rust
use ed25519_dalek::{SigningKey, VerifyingKey};
use zeroize::ZeroizeOnDrop;
use rand::rngs::OsRng;

/// Private key with ZeroizeOnDrop — memory zeroed on drop
#[derive(ZeroizeOnDrop)]
pub struct PrivateKey {
    inner: SigningKey,  // 32 bytes, implements ZeroizeOnDrop
}

impl PrivateKey {
    pub fn new() -> Self {
        Self { inner: SigningKey::generate(&mut OsRng) }
    }
    
    pub fn public_key(&self) -> PublicKey {
        PublicKey { inner: self.inner.verifying_key() }
    }
    
    pub fn sign(&self, data: &[u8]) -> Signature {
        // Uses ed25519-dalek's SigningKey::sign()
    }
}

/// Public key (32 bytes)
#[derive(Clone, PartialEq, Eq)]
pub struct PublicKey {
    inner: VerifyingKey,
}

impl PublicKey {
    pub fn to_bytes(&self) -> [u8; 32] { self.inner.to_bytes() }
    pub fn to_did(&self) -> PeerId { /* DID:key encoding */ }
    pub fn verify(&self, data: &[u8], sig: &Signature) -> bool { /* ... */ }
}

pub fn generate_keypair() -> (PrivateKey, PublicKey) {
    let private = PrivateKey::new();
    let public = private.public_key();
    (private, public)
}
```

#### `did.rs` — DID:key Derivation

```rust
use multibase::Base;
use multicodec::Codec;

/// Derive PeerId as DID:key from Ed25519 public key
/// Format: did:key:z<base58btc-encoded-multikey>
/// Multikey format: 0xed 0x01 <32-byte public key> (Ed25519 multicodec)
pub fn public_key_to_did(public_key: &PublicKey) -> PeerId {
    let mut multikey = Vec::with_capacity(34);
    multikey.push(0xed);      // multicodec: ed25519-pub (0xed01)
    multikey.push(0x01);
    multikey.extend_from_slice(&public_key.to_bytes());
    
    let encoded = multibase::encode(Base::Base58Btc, &multikey);
    PeerId(format!("did:key:{}", encoded))
}

/// Parse DID:key back to PublicKey (for verification)
pub fn did_to_public_key(did: &PeerId) -> Result<PublicKey> {
    // Strip "did:key:", decode base58btc, verify multicodec prefix, extract key
}
```

#### `keystore/fs.rs` — Filesystem Keystore

```rust
use age::{Encryptor, Decryptor};
use argon2::Argon2;

pub struct FsKeystore {
    path: PathBuf,  // ~/.chita/identities/
}

impl FsKeystore {
    pub fn new(path: impl AsRef<Path>) -> Self {
        Self { path: path.as_ref().to_path_buf() }
    }
    
    pub fn default() -> Result<Self> {
        let path = dirs::home_dir()
            .ok_or(IdentityError::NoHomeDir)?
            .join(".chita/identities");
        std::fs::create_dir_all(&path)?;
        // Set directory permissions 0o700
        #[cfg(unix)]
        std::os::unix::fs::PermissionsExt::set_permissions(&path, std::fs::Permissions::from_mode(0o700))?;
        Ok(Self { path })
    }
    
    fn identity_path(&self, name: &str) -> PathBuf {
        self.path.join(format!("{}.key", name))
    }
}

impl Keystore for FsKeystore {
    fn store(&self, name: &str, private_key: &PrivateKey, passphrase: &str) -> Result<()> {
        let path = self.identity_path(name);
        if path.exists() { return Err(IdentityError::AlreadyExists(name.to_string())); }
        
        // Encrypt private key bytes with age (X25519 + ChaCha20Poly1305, Argon2id)
        let plaintext = private_key.inner.to_bytes();  // 32 bytes
        let encryptor = Encryptor::with_user_passphrase(passphrase.as_bytes());
        let mut encrypted = Vec::new();
        {
            let mut writer = encryptor.wrap_output(&mut encrypted)?;
            writer.write_all(&plaintext)?;
            writer.finish()?;
        }
        
        // Write with 0o600 permissions
        std::fs::write(&path, encrypted)?;
        #[cfg(unix)]
        std::os::unix::fs::PermissionsExt::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        Ok(())
    }
    
    fn load(&self, name: &str, passphrase: &str) -> Result<PrivateKey> {
        let path = self.identity_path(name);
        let encrypted = std::fs::read(&path)?;
        
        let decryptor = Decryptor::new(&encrypted[..])?;
        let mut plaintext = Vec::new();
        decryptor.decrypt(&mut plaintext, passphrase.as_bytes())?;
        
        if plaintext.len() != 32 {
            return Err(IdentityError::DecryptionFailed("invalid key length".into()));
        }
        
        let mut key_bytes = [0u8; 32];
        key_bytes.copy_from_slice(&plaintext);
        let signing_key = SigningKey::from_bytes(&key_bytes)?;
        Ok(PrivateKey { inner: signing_key })
    }
    
    // delete, list, exists...
}
```

#### `passphrase.rs` — Passphrase Resolution

```rust
pub fn resolve_passphrase(
    cli_passphrase: Option<&str>,
    env_var: &str,
) -> Result<String> {
    // Priority: 1. CLI flag, 2. Environment variable, 3. TTY prompt
    if let Some(p) = cli_passphrase {
        return Ok(p.to_string());
    }
    
    if let Ok(p) = std::env::var(env_var) {
        return Ok(p);
    }
    
    // TTY prompt (rpassword)
    rpassword::prompt_password("Keystore passphrase: ")
        .map_err(|_| IdentityError::PassphraseRequired)
}
```

#### `identity.rs` — Identity Metadata

```rust
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Identity {
    pub name: String,
    pub peer_id: PeerId,              // did:key:z...
    pub public_key: PublicKey,
    pub created_at: DateTime<Utc>,
    pub last_used: Option<DateTime<Utc>>,
}

impl Identity {
    pub fn new(name: String, private_key: &PrivateKey) -> Self {
        let public_key = private_key.public_key();
        let peer_id = public_key.to_did();
        Self {
            name,
            peer_id,
            public_key,
            created_at: Utc::now(),
            last_used: None,
        }
    }
}
```

#### `error.rs` — IdentityError

```rust
#[derive(Debug, thiserror::Error)]
pub enum IdentityError {
    #[error("identity not found: {0}")]
    NotFound(String),
    
    #[error("decryption failed: {0}")]
    DecryptionFailed(String),
    
    #[error("identity already exists: {0}")]
    AlreadyExists(String),
    
    #[error("invalid passphrase: {0}")]
    InvalidPassphrase(String),
    
    #[error("invalid PEM: {0}")]
    InvalidPem(String),
    
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    
    #[error("no home directory found")]
    NoHomeDir,
    
    #[error("passphrase required: set CHITA_KEYSTORE_PASS or use --passphrase")]
    PassphraseRequired,
}
```

## Key Algorithms and Data Structures

### Ed25519 Signing (Constant-Time)

```rust
// Uses ed25519-dalek's SigningKey which implements constant-time signing
impl PrivateKey {
    pub fn sign(&self, data: &[u8]) -> Signature {
        let sig = self.inner.sign(data);
        Signature {
            algorithm: SignatureAlgorithm::Ed25519,
            public_key: self.public_key().to_bytes().to_vec(),
            signature: sig.to_bytes().to_vec(),
        }
    }
}
```

### Age Encryption (X25519 + ChaCha20Poly1305 + Argon2id)

```
┌─────────────────────────────────────────────────────────────┐
│                    AGE ENCRYPTION FLOW                       │
├─────────────────────────────────────────────────────────────┤
│  Passphrase                                                   │
│     │                                                         │
│     ▼                                                         │
│  Argon2id (m=65536, t=3, p=4)  ──▶  32-byte key              │
│     │                                                         │
│     ▼                                                         │
│  X25519 ECDH (ephemeral)  ──▶  Shared secret                 │
│     │                                                         │
│     ▼                                                         │
│  ChaCha20Poly1305 AEAD  ──▶  Ciphertext + MAC                │
│     │                                                         │
│     ▼                                                         │
│  Age armored format (BEARER/AGE header)                      │
└─────────────────────────────────────────────────────────────┘
```

**Security Properties**:
- Argon2id memory-hard KDF resists GPU/ASIC attacks
- X25519 provides forward secrecy (ephemeral keypair per encryption)
- ChaCha20Poly1305 provides authenticated encryption
- Age format includes version, algorithm identifiers for forward compatibility

### DID:key Encoding

```
Public Key (32 bytes) 
    │
    ▼
Multicodec prefix: 0xED 0x01 (ed25519-pub)
    │
    ▼
Base58BTC encoding (z-prefixed)
    │
    ▼
"did:key:z" + encoded
    │
    ▼
Example: did:key:z6MkhaXgBZDvD3Ej4K5L...
```

## Integration Points

### Upstream (chita-core)
- Uses: `ObjectId`, `PeerId`, `Signature`, `AuthorInfo`, `SignatureAlgorithm`
- Implements: `Signer`, `Verifier`, `IdentityProvider` traits
- Re-exports: `ChitaError` (wraps `IdentityError`)

### Downstream (chita-repository, chita-cli)
- `Repository::commit()` calls `IdentityProvider::current_identity()` → gets `PrivateKey` → signs commit
- `chita-cli` commands wire to `FsKeystore` and `generate_identity()`

### Dependency Graph

```
chita-core
    ↑
chita-identity
    ↑
chita-repository, chita-cli
```

## Testing Strategy

### Unit Tests

| Test | Description |
|------|-------------|
| `test_keypair_generation` | Generates valid Ed25519 keypair |
| `test_sign_verify_roundtrip` | Sign + verify with correct key returns true |
| `test_verify_wrong_key_fails` | Verify with different public key returns false |
| `test_did_key_format` | DID starts with "did:key:z", decodes to correct public key |
| `test_private_key_zeroize` | Memory zeroed after drop (memcheck/valgrind) |
| `test_pem_roundtrip` | Export PEM → import → identical signatures |
| `test_fs_keystore_store_load` | Store → load with correct passphrase succeeds |
| `test_fs_keystore_wrong_passphrase` | Load with wrong passphrase returns DecryptionFailed |
| `test_fs_keystore_permissions` | Created file has 0o600 permissions (Unix) |
| `test_passphrase_resolution_priority` | CLI > ENV > TTY priority order |

### Property Tests (proptest)

```rust
proptest! {
    #[test]
    fn prop_sign_verify_random_data(data in any::<Vec<u8>>()) {
        let (priv, pub) = generate_keypair();
        let sig = sign(&data, &priv)?;
        prop_assert!(verify(&data, &sig, &pub));
    }
    
    #[test]
    fn prop_did_roundtrip(key in any::<PublicKey>()) {
        let did = key.to_did();
        let recovered = did_to_public_key(&did)?;
        prop_assert_eq!(key.to_bytes(), recovered.to_bytes());
    }
    
    #[test]
    fn prop_keystore_encrypt_decrypt(key in any::<PrivateKey>(), pass in ".*") {
        let mut keystore = FsKeystore::new(tempdir())?;
        keystore.store("test", &key, &pass)?;
        let loaded = keystore.load("test", &pass)?;
        prop_assert_eq!(key.public_key().to_bytes(), loaded.public_key().to_bytes());
    }
}
```

### Benchmarks (Criterion)

```rust
// benches/identity.rs
c.bench_function("generate_keypair", |b| {
    b.iter(|| generate_keypair())
});

c.bench_function("sign_64kb", |b| {
    let (priv, _) = generate_keypair();
    let data = vec![0u8; 64_000];
    b.iter(|| sign(black_box(&data), black_box(&priv)))
});

c.bench_function("verify_64kb", |b| {
    let (priv, pub) = generate_keypair();
    let data = vec![0u8; 64_000];
    let sig = sign(&data, &priv).unwrap();
    b.iter(|| verify(black_box(&data), black_box(&sig), black_box(&pub)))
});

c.bench_function("age_encrypt_32b", |b| {
    let key = PrivateKey::new();
    let plaintext = key.inner.to_bytes();
    b.iter(|| age_encrypt(black_box(&plaintext), black_box("passphrase")))
});
```

**Targets**:
- Key generation: < 100ms
- Sign/verify 64KB: < 1ms
- Age encrypt/decrypt 32 bytes: < 50ms

### Integration Tests

- `tests/cli_identity.rs`: All identity CLI commands end-to-end
- `tests/keystore_concurrent.rs`: Concurrent load/store from multiple threads
- `tests/age_interop.rs`: Decrypt keystore file with `age` CLI tool

### Fuzz Tests

- `fuzz/pem_parse.rs`: Fuzz PEM parser with malformed input
- `fuzz/did_parse.rs`: Fuzz DID:key parser

## Performance Considerations

### Memory Safety

- `PrivateKey` uses `ZeroizeOnDrop` — critical for preventing key material in:
  - Core dumps
  - Swap files
  - Debugger memory inspection
  - Accidental logging (Debug impl must not expose key bytes)

### Argon2id Performance

- Parameters (m=65536, t=3, p=4): ~64MB memory, ~100-200ms on modern CPU
- Acceptable for interactive use (identity generation is infrequent)
- For CI: `CHITA_KEYSTORE_PASS` avoids TTY prompt but same KDF cost

### File I/O

- Keystore operations are synchronous (small files, < 1KB)
- No async needed — keystore access is not on hot path for commits
- Directory creation with 0o700 on first use

## Migration/Compatibility Notes

### Keystore Format Versioning

- Current format: age v1 (X25519 + ChaCha20Poly1305, Argon2id)
- File extension: `.key` (opaque, version detected by age header)
- Future: Add version field in metadata file `~/.chita/identities/metadata.toml`

### DID:key Stability

- DID:key format is stable per W3C spec
- Multicodec prefix 0xED01 for Ed25519 is registered
- No migration needed for existing identities

### PEM Format

- Uses standard PKCS#8 format for private keys
- Compatible with OpenSSL, ssh-keygen, other tools
- Import validates key is Ed25519 (rejects RSA, ECDSA)

## Risks and Mitigations

| Risk | Likelihood | Impact | Mitigation |
|------|------------|--------|------------|
| Private key in memory dump | Medium | Critical | ZeroizeOnDrop + `secrecy` crate for `Secret<PrivateKey>` |
| Weak passphrase | High | High | Enforce minimum entropy (reject < 12 chars, common passwords) |
| Argon2id params too slow | Low | UX | Benchmark on target hardware; consider m=32768 for mobile |
| Age crate vulnerability | Low | High | Pin version; monitor security advisories; vendor if needed |
| File permission leak on Windows | Medium | Medium | Use `std::fs::set_permissions` with readonly; document limitation |
| TTY prompt in non-interactive | Medium | UX | Clear error message suggesting ENV var; CI docs |

---

*Generated for foundation change — Phase 1 Core*
*Topic key: `sdd/foundation/design/chita-identity`*