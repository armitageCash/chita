use crate::error::{CliError, Result};
use chita_identity::{default_keystore_path, verify, FsKeystore, Keystore, PublicKey, Signature};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    #[serde(alias = "Director")]
    Director,
    #[serde(alias = "ReleaseManager", alias = "release-manager")]
    ReleaseManager,
    #[serde(alias = "Signer")]
    Signer,
    #[serde(alias = "Maintainer")]
    Maintainer,
    #[serde(alias = "Viewer")]
    Viewer,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Policy {
    pub version: u32,
    pub director: String, // identity name
    pub roles: BTreeMap<String, Role>, // identity name -> role
    pub updated_at: String,
}

impl Default for Policy {
    fn default() -> Self {
        Self { version: 1, director: String::new(), roles: BTreeMap::new(), updated_at: chrono::Utc::now().to_rfc3339() }
    }
}

pub fn policy_path(repo_path: &Path) -> std::path::PathBuf { repo_path.join(".chita").join("policy.json") }

pub fn load_policy(repo_path: &Path) -> Policy {
    let p = policy_path(repo_path);
    std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save_policy(repo_path: &Path, policy: &Policy) -> Result<()> {
    let p = policy_path(repo_path);
    if let Some(parent) = p.parent() { std::fs::create_dir_all(parent).map_err(CliError::Io)?; }
    std::fs::write(p, serde_json::to_string_pretty(policy).map_err(|e| CliError::Generic{message:e.to_string()})?).map_err(CliError::Io)
}

pub fn role_for(policy: &Policy, identity: &str) -> Option<Role> {
    if !policy.director.is_empty() && policy.director == identity { return Some(Role::Director); }
    policy.roles.get(identity).cloned()
}

pub fn can_sign_release(role: Option<&Role>) -> bool { matches!(role, Some(Role::Director) | Some(Role::Signer)) }
pub fn can_publish_release(role: Option<&Role>) -> bool { matches!(role, Some(Role::Director) | Some(Role::ReleaseManager)) }
pub fn can_manage_policy(role: Option<&Role>) -> bool { matches!(role, Some(Role::Director)) }

fn passphrase() -> Result<String> {
    std::env::var("CHITA_KEYSTORE_PASS").map_err(|_| CliError::Generic{message:"CHITA_KEYSTORE_PASS no disponible para firmar (configura la variable de entorno de la sesión)".to_string()})
}

fn hex_encode(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{:02x}", b)).collect() }
fn hex_decode(s: &str) -> Result<Vec<u8>> {
    if s.len() % 2 != 0 { return Err(CliError::Generic{message:"hex inválido".to_string()}); }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i+2],16).map_err(|e| CliError::Generic{message:e.to_string()})).collect()
}

pub async fn sign_bytes(identity_name: &str, data: &[u8]) -> Result<(String, String)> {
    let path = default_keystore_path().map_err(|e| CliError::Generic{message:e.to_string()})?;
    let ks = FsKeystore::new(path);
    let pass = passphrase()?;
    let key = ks.load(identity_name, &pass).await.map_err(|e| CliError::Generic{message:e.to_string()})?;
    let sig = key.sign(data);
    let pubkey = hex_encode(&key.public_key().to_bytes());
    let sig_hex = hex_encode(sig.signature_bytes()) + &hex_encode(sig.public_key());
    // store as sig64+pub32 hex (96 bytes) so we can reconstruct
    let _ = &sig;
    Ok((sig_hex, pubkey))
}

pub fn verify_bytes(pubkey_hex: &str, data: &[u8], sig_hex: &str) -> Result<bool> {
    let pk_bytes = hex_decode(pubkey_hex)?;
    let pk_arr: [u8;32] = pk_bytes.try_into().map_err(|_| CliError::Generic{message:"pubkey inválida".to_string()})?;
    let pk = PublicKey::from_bytes(pk_arr).map_err(|e| CliError::Generic{message:e.to_string()})?;

    let raw = hex_decode(sig_hex)?;
    // format: signature(64) + public_key(32)
    if raw.len() != 96 { return Err(CliError::Generic{message:"firma inválida (longitud)".to_string()}); }
    let mut sig_arr = [0u8;64]; sig_arr.copy_from_slice(&raw[..64]);
    let mut sig_pk = [0u8;32]; sig_pk.copy_from_slice(&raw[64..96]);
    let sig = Signature::new_ed25519(sig_pk, sig_arr);
    Ok(verify(data, &sig, &pk))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new(); h.update(bytes); format!("{:x}", h.finalize())
}
