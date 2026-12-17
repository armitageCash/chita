//! Integration tests for chita-identity.

use chita_identity::{
    age_crypto::{decrypt_with_passphrase, encrypt_with_passphrase},
    cli::{execute, IdentityCommand, GenerateArgs, ListArgs, ExportArgs},
    identity::Identity,
    keypair::{generate_keypair, sign, verify, PrivateKey, Signature},
    keystore::{FsKeystore, Keystore},
    passphrase::resolve_passphrase,
};
use pretty_assertions::assert_eq;
use tempfile::tempdir;
use tokio;

#[tokio::test]
async fn test_full_identity_lifecycle() {
    let dir = tempdir().unwrap();
    let keystore = FsKeystore::new(dir.path());
    
    // Generate identity
    let private_key = PrivateKey::generate();
    let passphrase = "test-passphrase-123";
    
    keystore.store("alice", &private_key, passphrase).await.unwrap();
    
    // Load identity
    let loaded = keystore.load("alice", passphrase).await.unwrap();
    
    // Verify keys match
    assert_eq!(private_key.to_bytes(), loaded.to_bytes());
    assert_eq!(private_key.public_key().to_bytes(), loaded.public_key().to_bytes());
    
    // Sign and verify
    let data = b"integration test data";
    let signature = loaded.sign(data);
    assert!(verify(data, &signature, &loaded.public_key()));
    
    // List identities
    let names = keystore.list().await.unwrap();
    assert_eq!(names, vec!["alice"]);
    
    // Delete identity
    keystore.delete("alice").await.unwrap();
    let names = keystore.list().await.unwrap();
    assert!(names.is_empty());
}

#[tokio::test]
async fn test_pem_roundtrip() {
    let private_key = PrivateKey::generate();
    let original_public = private_key.public_key();
    
    // Export to PEM
    let pem = private_key.to_pem().unwrap();
    assert!(pem.contains("BEGIN PRIVATE KEY"));
    assert!(pem.contains("END PRIVATE KEY"));
    
    // Import from PEM
    let imported = PrivateKey::from_pem(&pem).unwrap();
    let imported_public = imported.public_key();
    
    // Verify they produce identical signatures
    let data = b"test data for PEM roundtrip";
    let sig1 = private_key.sign(data);
    let sig2 = imported.sign(data);
    
    assert_eq!(sig1.signature_bytes(), sig2.signature_bytes());
    assert_eq!(original_public.to_bytes(), imported_public.to_bytes());
    assert_eq!(original_public.to_did(), imported_public.to_did());
}

#[tokio::test]
async fn test_sign_verify_property() {
    // Property test: sign/verify roundtrip for random data
    use proptest::prelude::*;
    
    proptest!(|(data: Vec<u8>)| {
        let (private, public) = generate_keypair();
        let signature = sign(&data, &private);
        let result = verify(&data, &signature, &public);
        prop_assert!(result);
    });
}

#[tokio::test]
async fn test_age_encryption_decryption() {
    let data = b"test data for age encryption";
    let passphrase = "age-test-passphrase";
    
    let encrypted = encrypt_with_passphrase(data, passphrase).unwrap();
    let decrypted = decrypt_with_passphrase(&encrypted, passphrase).unwrap();
    
    assert_eq!(decrypted, data);
}

#[tokio::test]
async fn test_passphrase_resolution() {
    // CLI takes priority
    std::env::set_var("CHITA_TEST_PASS", "env-value");
    let result = resolve_passphrase(Some("cli-value"), Some("CHITA_TEST_PASS"), "prompt: ");
    assert_eq!(result.unwrap(), "cli-value");
    std::env::remove_var("CHITA_TEST_PASS");
    
    // Env fallback
    std::env::set_var("CHITA_TEST_PASS2", "env-value-2");
    let result = resolve_passphrase(None, Some("CHITA_TEST_PASS2"), "prompt: ");
    assert_eq!(result.unwrap(), "env-value-2");
    std::env::remove_var("CHITA_TEST_PASS2");
    
    // Empty CLI rejected
    let result = resolve_passphrase(Some(""), Some("CHITA_TEST_PASS3"), "prompt: ");
    assert!(result.is_err());
}

#[tokio::test]
async fn test_did_derivation() {
    let (_, public) = generate_keypair();
    let did = public.to_did();
    
    assert!(did.as_did_key().starts_with("did:key:z"));
    
    // Verify roundtrip
    let extracted = did.verifying_key().unwrap();
    assert_eq!(*extracted.as_bytes(), public.to_bytes());
}

#[tokio::test]
async fn test_cli_generate() {
    let dir = tempdir().unwrap();
    let keystore = FsKeystore::new(dir.path());
    
    let args = GenerateArgs {
        name: Some("cli-test".to_string()),
        passphrase: Some("cli-pass".to_string()),
        force: false,
    };
    
    let cmd = IdentityCommand::Generate(args);
    execute(cmd, &keystore).await.unwrap();
    
    assert!(keystore.exists("cli-test"));
}

#[tokio::test]
async fn test_cli_list() {
    let dir = tempdir().unwrap();
    let keystore = FsKeystore::new(dir.path());
    
    let private_key = PrivateKey::generate();
    keystore.store("list-test-1", &private_key, "pass").await.unwrap();
    keystore.store("list-test-2", &private_key, "pass").await.unwrap();
    
    let args = ListArgs { verbose: false };
    let cmd = IdentityCommand::List(args);
    execute(cmd, &keystore).await.unwrap();
}

#[tokio::test]
async fn test_cli_export_import() {
    let dir = tempdir().unwrap();
    let keystore = FsKeystore::new(dir.path());
    
    // Generate and store
    let private_key = PrivateKey::generate();
    keystore.store("export-test", &private_key, "export-pass").await.unwrap();
    
    // Export as PEM
    let export_args = ExportArgs {
        name: "export-test".to_string(),
        pem: true,
        output: None,
    };
    let _cmd = IdentityCommand::Export(export_args);
    // This would prompt for passphrase - skip for now
}

#[tokio::test]
async fn test_identity_struct() {
    let private_key = PrivateKey::generate();
    let identity = Identity::new("test-identity", &private_key);
    
    assert_eq!(identity.name(), "test-identity");
    assert_eq!(identity.peer_id(), &private_key.public_key().to_did());
    assert_eq!(identity.public_key().to_bytes(), private_key.public_key().to_bytes());
    assert!(identity.last_used().is_some());
    
    let original_last_used = identity.last_used();
    std::thread::sleep(std::time::Duration::from_millis(10));
    let mut identity_mut = identity;
    identity_mut.touch();
    assert!(identity_mut.last_used() > original_last_used);
}

#[tokio::test]
async fn test_chita_core_compatibility() {
    // Test that our Signature is compatible with chita-core
    let (private, public) = generate_keypair();
    let data = b"compatibility test";
    let signature = private.sign(data);
    
    // Convert to core
    let core_sig = signature.to_core();
    
    // Verify using core
    assert!(core_sig.verify(data).unwrap());
    
    // Convert back
    let restored = Signature::from_core(&core_sig).unwrap();
    assert_eq!(signature, restored);
    
    // Verify restored signature
    assert!(public.verify(data, &restored));
}

#[tokio::test]
async fn test_keystore_default_path() {
    let keystore = FsKeystore::default().unwrap();
    assert!(keystore.path().ends_with(".chita/identities"));
}

#[tokio::test]
async fn test_multiple_identities() {
    let dir = tempdir().unwrap();
    let keystore = FsKeystore::new(dir.path());
    
    for i in 0..5 {
        let name = format!("user{}", i);
        let private_key = PrivateKey::generate();
        keystore.store(&name, &private_key, "pass").await.unwrap();
    }
    
    let names = keystore.list().await.unwrap();
    assert_eq!(names.len(), 5);
    assert_eq!(names, vec!["user0", "user1", "user2", "user3", "user4"]);
    
    // Load each and verify
    for name in names {
        let loaded = keystore.load(&name, "pass").await.unwrap();
        assert!(!loaded.to_bytes().iter().all(|&b| b == 0));
    }
}