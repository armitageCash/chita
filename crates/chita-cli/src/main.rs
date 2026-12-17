//! Main entry point for chita CLI

use chita_cli::run;
use std::process::ExitCode;
use tokio::signal;

#[tokio::main]
async fn main() -> ExitCode {
    // Set up signal handler for SIGINT (Ctrl+C)
    let ctrlc_handler = tokio::spawn(async {
        signal::ctrl_c().await.expect("Failed to listen for Ctrl+C");
        // Cleanup would go here (release locks, remove temp files, etc.)
        std::process::exit(130);
    });
    
    // Parse command line arguments
    let args: Vec<String> = std::env::args().collect();
    
    // Run the CLI
    let exit_code = match run(args).await {
        Ok(code) => code,
        Err(e) => {
            eprintln!("{}", e);
            e.exit_code()
        }
    };
    
    // Cancel the signal handler
    ctrlc_handler.abort();
    
    ExitCode::from(exit_code as u8)
}

// For testing without tokio
#[cfg(test)]
mod tests {
    
    
    #[test]
    fn test_main() {
        // This is just a placeholder - actual tests are in lib.rs
    }
}