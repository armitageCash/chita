# Technical Design: chita-cli

## Overview

chita-cli provides the command-line interface for Chita, wiring all core commands to their implementations in chita-repository, chita-identity, chita-object-store, and chita-storage. It implements repository commands (init, add, commit, status, log, show), identity management commands (generate, list, use, export, import, delete), configuration commands (config get/set with global and repo-local scopes), and output formatting (human-readable default, JSON with --json, machine-parseable). Uses clap for command parsing with subcommand structure.

## Architecture

### Design Principles

1. **Command → Handler → Trait Wiring**: Each CLI command maps to a handler function that calls trait methods (Repository, IdentityProvider, Storage).
2. **Repository Discovery**: Walk up from CWD to find `.chita/` directory (Git-compatible).
3. **Config Precedence**: CLI flags > repo-local config > global config > defaults.
4. **Output Formatters**: Human (colored, tabular), JSON (structured), Porcelain (stable, machine-parseable).
5. **Passphrase Resolution**: --passphrase flag > CHITA_KEYSTORE_PASS env > TTY prompt (rpassword).
6. **Error Handling**: Actionable messages with suggestions, correct exit codes.
7. **Signal Handling**: SIGINT cleanup (temp files, locks).

### Key Architectural Decisions

| Decision | Rationale |
|----------|-----------|
| clap 4.x derive API | Modern, type-safe, auto-generates help/completions |
| Global flags (--json, --porcelain, --repo) | Consistent across all commands; parsed once at root |
| Handler functions return `Result<String>` | Separates business logic from output formatting |
| OutputFormat enum + format_output() | Single formatting point; easy to add new formats |
| Repository discovery function | Reusable; matches Git behavior exactly |
| Config loading with precedence | Explicit, predictable, testable |
| Exit codes: 0=ok, 1=error, 2=usage, 127=no-repo | Standard Unix conventions; scriptable |

### Module Structure

```
chita-cli/
├── src/
│   ├── main.rs             // Entry point, Cli struct, run()
│   ├── cli.rs              // Clap command definitions (Cli, Command, Args)
│   ├── handlers/
│   │   ├── mod.rs          // Handler registry, dispatch
│   │   ├── init.rs         // cmd_init
│   │   ├── add.rs          // cmd_add
│   │   ├── commit.rs       // cmd_commit
│   │   ├── status.rs       // cmd_status
│   │   ├── log.rs          // cmd_log
│   │   ├── show.rs         // cmd_show
│   │   ├── identity.rs     // cmd_identity (all subcommands)
│   │   ├── config.rs       // cmd_config (get/set)
│   │   └── completion.rs   // cmd_completion
│   ├── output/
│   │   ├── mod.rs          // OutputFormat, format_output()
│   │   ├── human.rs        // Human-readable formatting
│   │   ├── json.rs         // JSON serialization
│   │   └── porcelain.rs    // Porcelain (machine-parseable) formatting
│   ├── config_loader.rs    // load_config(), discover_repo()
│   ├── passphrase.rs       // resolve_passphrase()
│   ├── error.rs            // CliError, exit codes
│   └── signals.rs          // SIGINT handler
```

### File Organization Details

#### `cli.rs` — Clap Command Definitions

```rust
use clap::{Parser, Subcommand, Args, ValueEnum};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "chita", version, about = "Chita distributed version control")]
pub struct Cli {
    #[command(subcommand)]
    command: Command,
    
    // Global flags
    #[arg(long, global = true, help = "Output as JSON")]
    json: bool,
    
    #[arg(long, global = true, help = "Machine-parseable output")]
    porcelain: bool,
    
    #[arg(long, global = true, help = "Disable colored output")]
    no_color: bool,
    
    #[arg(long, global = true, value_name = "PATH", help = "Repository path")]
    repo: Option<PathBuf>,
    
    #[arg(long, global = true, value_name = "FILE", help = "Config file")]
    config: Option<PathBuf>,
}

#[derive(Subcommand)]
pub enum Command {
    #[command(about = "Initialize a new repository")]
    Init(InitArgs),
    
    #[command(about = "Stage files for commit")]
    Add(AddArgs),
    
    #[command(about = "Create a commit from staged changes")]
    Commit(CommitArgs),
    
    #[command(about = "Show working tree status")]
    Status(StatusArgs),
    
    #[command(about = "Show commit history")]
    Log(LogArgs),
    
    #[command(about = "Show commit, tree, or blob")]
    Show(ShowArgs),
    
    #[command(about = "Manage identities")]
    Identity(IdentityCommand),
    
    #[command(about = "Get/set configuration")]
    Config(ConfigCommand),
    
    #[command(about = "Generate shell completions")]
    Completion(CompletionArgs),
}

// ... Args structs for each command (see spec for full definitions)
```

#### `main.rs` — Entry Point

```rust
use chita_cli::{Cli, Command, OutputFormat, run};
use clap::Parser;
use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    // Install signal handler
    setup_signal_handler();
    
    // Parse CLI
    let cli = Cli::parse();
    
    // Determine output format
    let format = if cli.json { OutputFormat::Json }
                 else if cli.porcelain { OutputFormat::Porcelain }
                 else { OutputFormat::Human };
    
    // Disable colors if requested
    if cli.no_color { colored::control::set_override(false); }
    
    // Run command
    let result = run(cli.command, format, cli.repo, cli.config).await;
    
    match result {
        Ok(output) => {
            println!("{}", output);
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {}", e);
            ExitCode::from(e.exit_code())
        }
    }
}

fn setup_signal_handler() {
    ctrlc::set_handler(|| {
        // Cleanup: remove temp files, release locks
        cleanup_temp_files();
        release_locks();
        std::process::exit(130);  // SIGINT exit code
    }).expect("Failed to set signal handler");
}
```

#### `handlers/mod.rs` — Command Dispatch

```rust
use chita_core::ChitaConfig;
use chita_repository::Repository;
use chita_storage::FsStorage;
use chita_identity::FsKeystore;
use crate::{OutputFormat, CliError, config_loader, passphrase};

pub async fn run(
    command: Command,
    format: OutputFormat,
    repo_path: Option<PathBuf>,
    config_path: Option<PathBuf>,
) -> Result<String, CliError> {
    match command {
        Command::Init(args) => cmd_init(args, format).await,
        Command::Add(args) => cmd_add(args, format, repo_path).await,
        Command::Commit(args) => cmd_commit(args, format, repo_path, config_path).await,
        Command::Status(args) => cmd_status(args, format, repo_path).await,
        Command::Log(args) => cmd_log(args, format, repo_path).await,
        Command::Show(args) => cmd_show(args, format, repo_path).await,
        Command::Identity(cmd) => cmd_identity(cmd, format, config_path).await,
        Command::Config(cmd) => cmd_config(cmd, format, repo_path, config_path).await,
        Command::Completion(args) => cmd_completion(args, format),
    }
}

// Repository commands need repo path
async fn with_repo<F, R>(
    repo_path: Option<PathBuf>,
    config_path: Option<PathBuf>,
    f: F,
) -> Result<R, CliError>
where
    F: FnOnce(&Repository) -> Result<R, CliError>,
{
    let repo_path = repo_path.or_else(discover_repo)?;
    let storage = FsStorage::open(&repo_path).await?;
    let config = config_loader::load_config(&repo_path, config_path.as_deref())?;
    let identity = FsKeystore::default()?.into_provider()?;
    let repo = Repository::from_storage(storage, config, identity)?;
    f(&repo)
}
```

#### `handlers/init.rs` — Init Command

```rust
use chita_core::ChitaConfig;
use chita_repository::Repository;
use chita_storage::FsStorage;
use crate::{OutputFormat, CliError, config_loader};

pub async fn cmd_init(args: InitArgs, format: OutputFormat) -> Result<String, CliError> {
    let path = args.path.unwrap_or_else(|| std::env::current_dir().unwrap());
    let config = ChitaConfig::default();  // Will be overridden by config_loader if exists
    
    let repo = Repository::init(&path, config)?;
    
    let msg = format!("Initialized empty Chita repository in {}", 
                      path.join(".chita").display());
    
    Ok(format_output(&msg, format))
}
```

#### `handlers/commit.rs` — Commit Command

```rust
use chita_core::AuthorInfo;
use chita_repository::Repository;
use crate::{OutputFormat, CliError, passphrase};

pub async fn cmd_commit(
    args: CommitArgs, 
    format: OutputFormat,
    repo_path: Option<PathBuf>,
    config_path: Option<PathBuf>,
) -> Result<String, CliError> {
    with_repo(repo_path, config_path, |repo| {
        // Parse author override
        let author = args.author.map(|s| parse_author(&s))
            .transpose()?;
        
        // Resolve passphrase for signing
        let passphrase = passphrase::resolve_passphrase(args.passphrase.as_deref())?;
        std::env::set_var("CHITA_KEYSTORE_PASS", &passphrase);
        
        // Create commit
        let commit_id = repo.commit(&args.message, author)?;
        
        // Format output
        let commit = repo.show_commit(commit_id)?;
        let output = CommitOutput {
            id: commit_id.to_string(),
            short_id: commit_id.short(),
            message: commit.message,
            author: commit.author,
        };
        
        Ok(format_output(&output, format))
    }).await
}

#[derive(Serialize)]
struct CommitOutput {
    id: String,
    short_id: String,
    message: String,
    author: AuthorInfo,
}
```

#### `handlers/identity.rs` — Identity Commands

```rust
use chita_identity::{FsKeystore, Identity, generate_identity, PrivateKey};
use crate::{OutputFormat, CliError, passphrase};

pub async fn cmd_identity(
    cmd: IdentityCommand,
    format: OutputFormat,
    config_path: Option<PathBuf>,
) -> Result<String, CliError> {
    let keystore = FsKeystore::default()?;
    
    match cmd {
        IdentityCommand::Generate { name, passphrase: cli_pass } => {
            let passphrase = passphrase::resolve_passphrase(cli_pass.as_deref())?;
            let identity = generate_identity(&keystore, name.as_deref(), Some(&passphrase))?;
            Ok(format_output(&IdentityOutput::from(identity), format))
        }
        IdentityCommand::List => {
            let identities = keystore.list()?;
            let outputs: Vec<_> = identities.into_iter()
                .map(|name| keystore.load(&name, &passphrase::resolve_passphrase(None)?).map(|k| IdentityOutput::from(k)))
                .collect::<Result<_, _>>()?;
            Ok(format_output(&IdentityListOutput { identities: outputs }, format))
        }
        IdentityCommand::Use { name } => {
            // Update config
            let mut config = config_loader::load_global_config()?;
            config.identity.default_identity = Some(name.clone());
            config_loader::save_global_config(&config)?;
            Ok(format!("Switched to identity '{}'", name))
        }
        IdentityCommand::Export { name, pem, output } => {
            let passphrase = passphrase::resolve_passphrase(None)?;
            let private_key = keystore.load(&name, &passphrase)?;
            let output_str = if pem { private_key.to_pem()? } else { private_key.public_key().to_pem()? };
            if let Some(path) = output { std::fs::write(path, &output_str)?; }
            Ok(output_str)
        }
        IdentityCommand::Import { file, name, passphrase: cli_pass } => {
            let passphrase = passphrase::resolve_passphrase(cli_pass.as_deref())?;
            let pem = std::fs::read_to_string(&file)?;
            let private_key = PrivateKey::from_pem(&pem)?;
            let identity_name = name.unwrap_or_else(|| file.stem().unwrap().to_string_lossy().to_string());
            let identity = generate_identity(&keystore, &identity_name, Some(&passphrase))?;
            Ok(format_output(&IdentityOutput::from(identity), format))
        }
        IdentityCommand::Delete { name, force } => {
            if !force {
                // Confirm
            }
            keystore.delete(&name)?;
            // Remove from config if default
            let mut config = config_loader::load_global_config()?;
            if config.identity.default_identity.as_deref() == Some(&name) {
                config.identity.default_identity = None;
                config_loader::save_global_config(&config)?;
            }
            Ok(format!("Deleted identity '{}'", name))
        }
    }
}

#[derive(Serialize)]
struct IdentityOutput {
    name: String,
    peer_id: String,
    created_at: String,
    last_used: Option<String>,
}

#[derive(Serialize)]
struct IdentityListOutput {
    identities: Vec<IdentityOutput>,
}
```

#### `output/mod.rs` — Output Formatting

```rust
use serde::Serialize;
use crate::OutputFormat;

pub fn format_output<T: Serialize>(data: &T, format: OutputFormat) -> Result<String> {
    match format {
        OutputFormat::Human => format_human(data),
        OutputFormat::Json => serde_json::to_string_pretty(data).map_err(Into::into),
        OutputFormat::Porcelain => format_porcelain(data),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFormat {
    Human,
    Json,
    Porcelain,
}
```

#### `output/human.rs` — Human-Readable Formatting

```rust
use colored::*;
use comfy_table::{Table, Cell, Attribute};

pub fn format_human<T: Serialize>(data: &T) -> Result<String> {
    // Type-specific formatting
    // Uses colored output, tables, structured layout
    // Respects NO_COLOR env var (handled in main)
}

fn format_status_human(status: &StatusOutput) -> String {
    let mut out = String::new();
    
    if !status.staged.is_empty() {
        out.push_str("Staged changes:\n");
        let mut table = Table::new();
        table.set_header(vec!["Status", "Path"]);
        for entry in &status.staged {
            let status_char = match entry.index_status {
                'A' => "A".green(),
                'M' => "M".yellow(),
                'D' => "D".red(),
                _ => "?".normal(),
            };
            table.add_row(vec![Cell::new(status_char), Cell::new(&entry.path)]);
        }
        out.push_str(&table.to_string());
        out.push('\n');
    }
    
    // ... unstaged, untracked
    
    out
}

fn format_log_human(log: &LogOutput) -> String {
    let mut out = String::new();
    for commit in &log.commits {
        if log.oneline {
            out.push_str(&format!("{} {} ({})\n", 
                commit.short_id.yellow(),
                commit.message.lines().next().unwrap_or(""),
                commit.author.name.blue()
            ));
        } else {
            out.push_str(&format!("commit {}\n", commit.id));
            out.push_str(&format!("Author: {} <{}>\n", commit.author.name, commit.author.email));
            out.push_str(&format!("Date:   {}\n", commit.author.timestamp));
            if let Some(sig) = &commit.signature {
                out.push_str(&format!("Signed by: {}\n", sig.public_key));
            }
            out.push_str(&format!("\n    {}\n\n", commit.message));
        }
    }
    out
}
```

#### `output/porcelain.rs` — Machine-Parseable Formatting

```rust
pub fn format_porcelain<T: Serialize>(data: &T) -> Result<String> {
    // Stable, documented format for scripting
    // No colors, no human-readable labels
    // Format: <status><space><path>\n
    // Status: A=added, M=modified, D=deleted, R=renamed, C=copied, ??=untracked
}

pub fn format_status_porcelain(status: &StatusOutput) -> String {
    let mut out = String::new();
    for entry in &status.staged {
        out.push_str(&format!("{}  {}\n", entry.index_status, entry.path));
    }
    for entry in &status.unstaged {
        out.push_str(&format!(" {} {}\n", entry.worktree_status, entry.path));
    }
    for path in &status.untracked {
        out.push_str(&format!("?? {}\n", path));
    }
    out
}
```

#### `config_loader.rs` — Config Loading with Precedence

```rust
use chita_core::ChitaConfig;
use std::path::Path;

pub fn load_config(repo_path: &Path, explicit_config: Option<&Path>) -> Result<ChitaConfig> {
    // 1. Start with defaults
    let mut config = ChitaConfig::default();
    
    // 2. Load global config (~/.chita/config.toml)
    if let Some(global) = global_config_path() {
        if global.exists() {
            config.merge_from_file(&global)?;
        }
    }
    
    // 3. Load repo-local config (.chita/config.toml)
    let local = repo_path.join(".chita/config.toml");
    if local.exists() {
        config.merge_from_file(&local)?;
    }
    
    // 4. Explicit config file (--config flag) - highest precedence
    if let Some(path) = explicit_config {
        config.merge_from_file(path)?;
    }
    
    Ok(config)
}

pub fn load_global_config() -> Result<ChitaConfig> {
    let path = global_config_path().ok_or(CliError::NoHomeDir)?;
    if path.exists() {
        ChitaConfig::from_file(&path)
    } else {
        Ok(ChitaConfig::default())
    }
}

pub fn save_global_config(config: &ChitaConfig) -> Result<()> {
    let path = global_config_path().ok_or(CliError::NoHomeDir)?;
    std::fs::create_dir_all(path.parent().unwrap())?;
    config.to_file(&path)
}

fn global_config_path() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".chita/config.toml"))
}
```

#### `passphrase.rs` — Passphrase Resolution

```rust
use rpassword::prompt_password;
use std::env;

pub fn resolve_passphrase(cli_passphrase: Option<&str>) -> Result<String, CliError> {
    // Priority: 1. CLI flag, 2. Environment variable, 3. TTY prompt
    if let Some(p) = cli_passphrase {
        return Ok(p.to_string());
    }
    
    if let Ok(p) = env::var("CHITA_KEYSTORE_PASS") {
        return Ok(p);
    }
    
    // Check if stdin is TTY
    if atty::is(atty::Stream::Stdin) {
        prompt_password("Keystore passphrase: ")
            .map_err(|_| CliError::PassphraseRequired)
    } else {
        Err(CliError::PassphraseRequired)
    }
}
```

#### `error.rs` — CliError with Exit Codes

```rust
#[derive(Debug, thiserror::Error)]
pub enum CliError {
    #[error("not a chita repository (or any parent up to mount point)")]
    NotARepository,
    
    #[error("unknown config key '{0}'. Valid keys: {1}")]
    ConfigKeyUnknown(String, String),
    
    #[error("identity '{0}' not found")]
    IdentityNotFound(String),
    
    #[error("identity '{0}' already exists")]
    IdentityAlreadyExists(String),
    
    #[error("passphrase required: set CHITA_KEYSTORE_PASS or use --passphrase")]
    PassphraseRequired,
    
    #[error("revision '{0}' not found")]
    InvalidRevision(String),
    
    #[error("working tree has unstaged changes")]
    WorkingTreeDirty,
    
    #[error("nothing to commit, working tree clean")]
    NothingToCommit,
    
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    
    #[error("repository error: {0}")]
    Repository(#[from] chita_repository::RepositoryError),
    
    #[error("identity error: {0}")]
    Identity(#[from] chita_identity::IdentityError),
    
    #[error("storage error: {0}")]
    Storage(#[from] chita_storage::StorageError),
}

impl CliError {
    pub fn exit_code(&self) -> u8 {
        match self {
            CliError::NotARepository => 127,
            CliError::ConfigKeyUnknown(_, _) => 2,
            CliError::IdentityNotFound(_) => 1,
            CliError::IdentityAlreadyExists(_) => 1,
            CliError::PassphraseRequired => 1,
            CliError::InvalidRevision(_) => 1,
            CliError::WorkingTreeDirty => 1,
            CliError::NothingToCommit => 1,
            _ => 1,
        }
    }
}
```

#### `signals.rs` — Signal Handling

```rust
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

static CLEANUP_HANDLERS: std::sync::Mutex<Vec<Box<dyn Fn() + Send + Sync>>> = 
    std::sync::Mutex::new(Vec::new());

static SHUTDOWN: AtomicBool = AtomicBool::new(false);

pub fn register_cleanup<F: Fn() + Send + Sync + 'static>(f: F) {
    CLEANUP_HANDLERS.lock().unwrap().push(Box::new(f));
}

pub fn setup_signal_handler() {
    ctrlc::set_handler(move || {
        if SHUTDOWN.swap(true, Ordering::SeqCst) {
            // Force exit on second SIGINT
            std::process::exit(130);
        }
        
        // Run cleanup handlers
        for handler in CLEANUP_HANDLERS.lock().unwrap().drain(..) {
            handler();
        }
        
        std::process::exit(130);
    }).expect("Failed to set signal handler");
}
```

## Key Algorithms and Data Structures

### Repository Discovery Algorithm

```
find_repo(start_path):
  current = start_path
  while current != root:
    if exists(current / ".chita"):
      return current
    current = current.parent()
  return NotFound
```

### Config Precedence Merge

```
Config = Defaults
  ⊕ Global (~/.chita/config.toml)
  ⊕ Local (.chita/config.toml)
  ⊕ Explicit (--config file)
  ⊕ CLI flags (--author, etc.)

Merge: Later sources override earlier for each key
```

### Output Format Selection

```
if --json:        JSON
else if --porcelain: Porcelain
else:             Human (colored if TTY)
```

## Integration Points

### Upstream Dependencies

| Crate | Used For |
|-------|----------|
| chita-core | ChitaConfig, ChitaError, types for output |
| chita-repository | Repository operations (init, add, commit, status, log, show) |
| chita-identity | Identity commands (generate, list, use, export, import, delete) |
| chita-storage | FsStorage for repository access |
| chita-protocol | Commit/Tree/Blob for show command output |
| clap | Command parsing |
| colored | Human output colors |
| comfy_table | Tabular output |
| rpassword | TTY passphrase prompt |
| ctrlc | SIGINT handling |

### Dependency Graph

```
chita-core, chita-repository, chita-identity, chita-storage, chita-protocol
    ↑
chita-cli
```

## Testing Strategy

### Unit Tests

| Test | Description |
|------|-------------|
| `test_cli_parse_all_commands` | All commands parse without error |
| `test_global_flags` | --json, --porcelain, --no-color, --repo, --config parsed |
| `test_repo_discovery` | Finds .chita from subdirectory; fails outside repo |
| `test_config_precedence` | Local > global > defaults; explicit file highest |
| `test_passphrase_resolution` | CLI > ENV > TTY priority |
| `test_exit_codes` | Each error variant returns correct exit code |
| `test_format_output_human` | Human output contains expected strings |
| `test_format_output_json` | Valid JSON, consistent field ordering |
| `test_format_output_porcelain` | Stable format, parseable |
| `test_signal_handler` | SIGINT runs cleanup, exits 130 |

### Integration Tests

- `tests/cli_integration.rs`: Full end-to-end test suite
  - `test_init_add_commit_status_log_show`: Round-trip
  - `test_identity_generate_list_use_commit`: Identity → commit signs
  - `test_config_get_set_global_local`: Precedence
  - `test_json_output_all_commands`: JSON valid for each command
  - `test_porcelain_output_stability`: Porcelain format matches spec
  - `test_repo_discovery_from_subdir`: Works from nested dir
  - `test_error_messages_actionable`: Errors contain suggestions

### Property Tests

```rust
proptest! {
    #[test]
    fn prop_porcelain_roundtrip(status in any::<StatusOutput>()) {
        let porcelain = format_porcelain(&status)?;
        let parsed = parse_porcelain(&porcelain)?;
        prop_assert_eq!(status, parsed);
    }
}
```

### Benchmarks (Criterion)

```rust
// benches/cli.rs
c.bench_function("cli_startup_cold", |b| {
    b.iter(|| {
        let output = run_cli(&["status"]).unwrap();
    })
});

c.bench_function("cli_startup_warm", |b| {
    // After first run, binary cached
    b.iter(|| run_cli(&["status"]))
});
```

**Targets**:
- Cold startup: < 200ms
- Warm startup: < 50ms

### Shell Completion Tests

- `tests/completion.rs`: Generated scripts for bash/zsh/fish/PowerShell/elvish load without errors

## Performance Considerations

### Startup Latency

- Minimize dependencies in CLI binary
- Lazy-load heavy crates (chita-repository, chita-storage) only when needed
- Use `clap` derive (not builder) for zero-cost parsing
- Avoid filesystem access until command requires it

### Memory

- Streaming output for large `log`/`show` (don't buffer entire output)
- JSON serialization uses `serde_json::to_writer` for streaming

### Concurrency

- CLI is single-threaded per invocation
- Repository operations use Storage transactions (see chita-storage)

## Migration/Compatibility Notes

### Porcelain Format Versioning

- Documented in `docs/cli-porcelain.md`
- Format: `<status><space><path>\n` with status codes: A, M, D, R, C, ??
- Version bump only on breaking change (major version)

### Config Schema

- `ChitaConfig` from chita-core defines all valid keys
- CLI validates keys against schema on `config set`
- Unknown keys rejected with helpful error listing valid keys

### Command Stability

- Core commands (init, add, commit, status, log, show) stable
- Identity/config commands stable
- New commands added as subcommands (no breaking changes)

## Risks and Mitigations

| Risk | Likelihood | Impact | Mitigation |
|------|------------|--------|------------|
| Clap version breaking changes | Low | Medium | Pin clap version; test upgrades |
| Config merge bugs | Medium | High | Property tests for all precedence combinations |
| Passphrase leak in logs | Low | Critical | Never log passphrase; use `secrecy::SecretString` |
| SIGINT during write corruption | Medium | High | Signal handler + transaction rollback in Storage |
| Color output in pipes | Medium | UX | Respect NO_COLOR, TERM=dumb; auto-detect TTY |
| Large output memory | Low | Medium | Stream JSON/porcelain; paginate human |

---

*Generated for foundation change — Phase 1 Core*
*Topic key: `sdd/foundation/design/chita-cli`*