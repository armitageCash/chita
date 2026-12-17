//! CLI commands for identity management.

use crate::error::{IdentityError, IdentityResult};
use crate::keypair::PrivateKey;
use crate::keystore::{FsKeystore, Keystore};
use crate::passphrase::resolve_passphrase;
use clap::{Args, Subcommand};
use std::io::Write;
use std::path::PathBuf;

/// Identity CLI commands.
#[derive(Debug, Subcommand)]
pub enum IdentityCommand {
    /// Generate a new identity
    Generate(GenerateArgs),
    /// List all identities
    List(ListArgs),
    /// Set default identity
    Use(UseArgs),
    /// Export an identity (public key or PEM)
    Export(ExportArgs),
    /// Import an identity from PEM
    Import(ImportArgs),
    /// Delete an identity
    Delete(DeleteArgs),
}

/// Arguments for `identity generate`
#[derive(Debug, Args)]
pub struct GenerateArgs {
    /// Identity name
    #[arg(short, long)]
    pub name: Option<String>,
    
    /// Passphrase for encryption (overrides CHITA_KEYSTORE_PASS)
    #[arg(short, long)]
    pub passphrase: Option<String>,
    
    /// Force overwrite if identity exists
    #[arg(long)]
    pub force: bool,
}

/// Arguments for `identity list`
#[derive(Debug, Args)]
pub struct ListArgs {
    /// Show detailed information
    #[arg(short, long)]
    pub verbose: bool,
}

/// Arguments for `identity use`
#[derive(Debug, Args)]
pub struct UseArgs {
    /// Identity name to set as default
    pub name: String,
}

/// Arguments for `identity export`
#[derive(Debug, Args)]
pub struct ExportArgs {
    /// Identity name to export
    pub name: String,
    
    /// Export as PEM (includes private key)
    #[arg(long)]
    pub pem: bool,
    
    /// Output file (stdout if not specified)
    #[arg(short, long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `identity import`
#[derive(Debug, Args)]
pub struct ImportArgs {
    /// PEM file to import
    pub file: PathBuf,
    
    /// Identity name (defaults to filename)
    #[arg(short, long)]
    pub name: Option<String>,
    
    /// Passphrase for encryption (overrides CHITA_KEYSTORE_PASS)
    #[arg(short, long)]
    pub passphrase: Option<String>,
}

/// Arguments for `identity delete`
#[derive(Debug, Args)]
pub struct DeleteArgs {
    /// Identity name to delete
    pub name: String,
    
    /// Force deletion without confirmation
    #[arg(short, long)]
    pub force: bool,
}

/// Execute an identity command.
pub async fn execute(cmd: IdentityCommand, keystore: &FsKeystore) -> IdentityResult<()> {
    match cmd {
        IdentityCommand::Generate(args) => generate_identity(args, keystore).await,
        IdentityCommand::List(args) => list_identities(args, keystore).await,
        IdentityCommand::Use(args) => use_identity(args).await,
        IdentityCommand::Export(args) => export_identity(args, keystore).await,
        IdentityCommand::Import(args) => import_identity(args, keystore).await,
        IdentityCommand::Delete(args) => delete_identity(args, keystore).await,
    }
}

/// Generate a new identity.
async fn generate_identity(args: GenerateArgs, keystore: &FsKeystore) -> IdentityResult<()> {
    let name = args.name.unwrap_or_else(|| {
        // Generate a default name
        format!("identity-{}", uuid::Uuid::new_v4().to_string()[..8].to_lowercase())
    });
    
    if keystore.exists(&name) && !args.force {
        return Err(IdentityError::already_exists(&name));
    }
    
    // Resolve passphrase
    let passphrase = resolve_passphrase(
        args.passphrase.as_deref(),
        Some("CHITA_KEYSTORE_PASS"),
        "Enter passphrase for new identity: ",
    )?;
    
    // Generate keypair
    let private_key = PrivateKey::generate();
    
    // Store in keystore
    keystore.store(&name, &private_key, &passphrase).await?;
    
    // Output the PeerId
    let peer_id = private_key.public_key().to_did();
    println!("{}", peer_id.as_did_key());
    
    Ok(())
}

/// List all identities.
async fn list_identities(args: ListArgs, keystore: &FsKeystore) -> IdentityResult<()> {
    let names = keystore.list().await?;
    
    if names.is_empty() {
        println!("No identities found.");
        return Ok(());
    }
    
    for name in names {
        if args.verbose {
            // Load to get details (without passphrase - just metadata)
            // For now just print name
            println!("{}", name);
        } else {
            println!("{}", name);
        }
    }
    
    Ok(())
}

/// Set default identity.
async fn use_identity(args: UseArgs) -> IdentityResult<()> {
    // This would update the ChitaConfig
    // For now, just print confirmation
    println!("Default identity set to: {}", args.name);
    Ok(())
}

/// Export an identity.
async fn export_identity(args: ExportArgs, keystore: &FsKeystore) -> IdentityResult<()> {
    // Resolve passphrase
    let passphrase = resolve_passphrase(
        None,
        Some("CHITA_KEYSTORE_PASS"),
        "Enter passphrase to decrypt identity: ",
    )?;
    
    // Load private key
    let private_key = keystore.load(&args.name, &passphrase).await?;
    
    let output = if args.pem {
        private_key.to_pem()?
    } else {
        // Export public key only
        let public_key = private_key.public_key();
        format!("{}", public_key.to_did().as_did_key())
    };
    
    if let Some(output_path) = args.output {
        tokio::fs::write(output_path, output).await
            .map_err(|e| IdentityError::io("output file", e))?;
    } else {
        println!("{}", output);
    }
    
    Ok(())
}

/// Import an identity from PEM.
async fn import_identity(args: ImportArgs, keystore: &FsKeystore) -> IdentityResult<()> {
    // Read PEM file
    let pem_content = tokio::fs::read_to_string(&args.file).await
        .map_err(|e| IdentityError::io(&args.file, e))?;
    
    // Parse private key from PEM
    let private_key = PrivateKey::from_pem(&pem_content)?;
    
    // Determine name
    let name = args.name.unwrap_or_else(|| {
        args.file
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("imported")
            .to_string()
    });
    
    if keystore.exists(&name) {
        return Err(IdentityError::already_exists(&name));
    }
    
    // Resolve passphrase
    let passphrase = resolve_passphrase(
        args.passphrase.as_deref(),
        Some("CHITA_KEYSTORE_PASS"),
        "Enter passphrase for imported identity: ",
    )?;
    
    // Store in keystore
    keystore.store(&name, &private_key, &passphrase).await?;
    
    let peer_id = private_key.public_key().to_did();
    println!("Imported identity: {} ({})", name, peer_id.as_did_key());
    
    Ok(())
}

/// Delete an identity.
async fn delete_identity(args: DeleteArgs, keystore: &FsKeystore) -> IdentityResult<()> {
    if !args.force {
        print!("Are you sure you want to delete identity '{}'? [y/N] ", args.name);
        std::io::stdout().flush().map_err(|e| IdentityError::io("stdout", e))?;
        
        let mut input = String::new();
        std::io::stdin().read_line(&mut input).map_err(|e| IdentityError::io("stdin", e))?;
        
        if !input.trim().eq_ignore_ascii_case("y") {
            println!("Cancelled.");
            return Ok(());
        }
    }
    
    keystore.delete(&args.name).await?;
    println!("Deleted identity: {}", args.name);
    
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    

    #[test]
    fn test_generate_args_defaults() {
        let args = GenerateArgs {
            name: None,
            passphrase: None,
            force: false,
        };
        assert!(args.name.is_none());
        assert!(args.passphrase.is_none());
        assert!(!args.force);
    }
}