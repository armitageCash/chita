//! chita-identity - Ed25519 keys, DIDs, signatures, verification

pub mod age_crypto;
pub mod cli;
pub mod error;
pub mod identity;
pub mod keypair;
pub mod keystore;
pub mod passphrase;

pub use crate::age_crypto::{decrypt_with_passphrase, encrypt_with_passphrase};
pub use crate::cli::{execute, IdentityCommand, GenerateArgs, ListArgs, UseArgs, ExportArgs, ImportArgs, DeleteArgs};
pub use crate::error::{IdentityError, IdentityResult};
pub use crate::identity::{generate_identity, Identity};
pub use crate::keypair::{generate_keypair, sign, verify, PrivateKey, PublicKey, Signature};
pub use crate::keystore::{default_keystore_path, FsKeystore, Keystore};
pub use crate::passphrase::{get_env_passphrase, prompt_passphrase, prompt_passphrase_confirmed, resolve_passphrase};

#[cfg(test)]
mod tests {
    // Integration tests
}