# Spec: chita-cli

## Overview

chita-cli provides the command-line interface for Chita, wiring all core commands to their implementations in chita-repository, chita-identity, chita-object-store, and chita-storage. It implements repository commands (init, add, commit, status, log, show), identity management commands (generate, list, use, export, import, delete), configuration commands (config get/set with global and repo-local scopes), and output formatting (human-readable default, JSON with --json, machine-parseable). Uses clap for command parsing with subcommand structure.

## Requirements

### Functional

- REQ-CLI-001: The system MUST provide `chita init [--path PATH] [--bare]` to initialize a new repository creating .chita/ with config, refs, objects/, index.sqlite.
- REQ-CLI-002: The system MUST provide `chita add <pathspec>...` to stage files/directories into the SQLite index with path → ObjectId mapping.
- REQ-CLI-003: The system MUST provide `chita commit [-m MESSAGE] [--author NAME <EMAIL>] [--sign]` to create a commit from staged changes, resolving parents from HEAD, signing with current identity.
- REQ-CLI-004: The system MUST provide `chita status [--short] [--porcelain]` showing staged, unstaged, and untracked files with correct status vs index.
- REQ-CLI-005: The system MUST provide `chita log [--oneline] [--graph] [-n COUNT] [--since DATE] [--until DATE] [REVISION_RANGE]` displaying commit history with signatures.
- REQ-CLI-006: The system MUST provide `chita show <revision>[:<path>] [--format FORMAT]` showing commit details, tree, or blob content.
- REQ-CLI-007: The system MUST provide `chita identity generate [--name NAME] [--passphrase PASS]` generating Ed25519 keypair, storing in keystore, outputting PeerId.
- REQ-CLI-008: The system MUST provide `chita identity list` showing all identities with name, PeerId, created date, last used.
- REQ-CLI-009: The system MUST provide `chita identity use <name>` setting default identity in config for subsequent commits.
- REQ-CLI-010: The system MUST provide `chita identity export <name> [--pem] [--output FILE]` exporting public key (default) or private key (--pem).
- REQ-CLI-011: The system MUST provide `chita identity import <file> [--name NAME] [--passphrase PASS]` importing PEM or age-encrypted key.
- REQ-CLI-012: The system MUST provide `chita identity delete <name> [--force]` removing identity from keystore and config.
- REQ-CLI-013: The system MUST provide `chita config get <key> [--global | --local]` reading from global (~/.chita/config.toml) or repo-local (.chita/config.toml).
- REQ-CLI-014: The system MUST provide `chita config set <key> <value> [--global | --local]` writing to appropriate config file with validation.
- REQ-CLI-015: The system MUST support output formats: human (default, colored, tabular), JSON (--json, structured), machine-parseable (--porcelain, stable format for scripting).
- REQ-CLI-016: The system MUST support global flags: --json, --porcelain, --no-color, --repo <PATH>, --config <FILE>, --help, --version.
- REQ-CLI-017: The system MUST discover repository root by walking up from CWD finding .chita/ directory (like git).
- REQ-CLI-018: The system MUST load identity passphrase from: TTY prompt (rpassword), CHITA_KEYSTORE_PASS env var, or --passphrase flag (in priority order).
- REQ-CLI-019: The system MUST validate config keys against known schema; reject unknown keys with helpful error.
- REQ-CLI-020: The system MUST provide bash/zsh/fish completion via `chita completion <shell>`.

### Non-Functional

- NFR-CLI-001: Command startup latency (cold) MUST be <200ms for simple commands (status, log -1).
- NFR-CLI-002: Human output MUST use colored output by default (respecting NO_COLOR, TERM=dumb).
- NFR-CLI-003: JSON output MUST be valid RFC 8259 with consistent field ordering.
- NFR-CLI-004: Porcelain output MUST be stable across versions — documented format, no breaking changes without major version.
- NFR-CLI-005: Error messages MUST be actionable — include suggested commands, file paths, config keys.
- NFR-CLI-006: All commands MUST return appropriate exit codes: 0=success, 1=general error, 2=usage error, 127=not a repository.
- NFR-CLI-007: CLI MUST handle SIGINT gracefully — cleanup temp files, release locks, exit 130.
- NFR-CLI-008: Help text MUST be comprehensive — examples for each subcommand, flag descriptions.

## Scenarios (Given/When/Then)

### Scenario: Initialize new repository
**Given** user in empty directory
**When** running `chita init`
**Then** creates .chita/ with config.toml, refs/heads/, refs/tags/, objects/, index.sqlite
**And** outputs "Initialized empty Chita repository in .chita/"
**And** exit code 0

### Scenario: Add files and commit
**Given** initialized repo with file "hello.txt" containing "world"
**When** running `chita add hello.txt`
**Then** stages file, computes BlobId, updates index.sqlite
**And** running `chita commit -m "initial commit"`
**Then** creates commit object, updates HEAD to new CommitId
**And** outputs commit short ID and message
**And** commit is signed with current identity

### Scenario: Status shows correct state
**Given** repo with committed "hello.txt", modified "hello.txt", new "new.txt"
**When** running `chita status`
**Then** shows "hello.txt" as modified (unstaged)
**And** shows "new.txt" as untracked
**And** running `chita status --short`
**Then** outputs " M hello.txt\n?? new.txt" (porcelain format)

### Scenario: Log displays history with signatures
**Given** repo with 3 commits, all signed
**When** running `chita log --oneline`
**Then** shows 3 lines: short-id subject (author)
**And** running `chita log --graph`
**Then** shows ASCII graph with commit hashes, refs, signatures
**And** each commit shows "Signed by: did:key:z..."

### Scenario: Show commit details
**Given** commit abc123 with tree, parent, author, message, signature
**When** running `chita show abc123`
**Then** displays commit header (tree, parent, author, committer, signature)
**And** displays full commit message
**And** running `chita show abc123:hello.txt`
**Then** displays blob content "world"

### Scenario: Identity generate and use
**Given** no identities exist
**When** running `chita identity generate --name alice --passphrase "secret"`
**Then** creates ~/.chita/identities/alice.key (0o600)
**And** outputs PeerId: did:key:z6Mk...
**And** running `chita identity list`
**Then** shows "alice  did:key:z6Mk...  2026-01-15  (current)"
**And** running `chita identity use alice`
**Then** sets config.identity.default_identity = "alice"

### Scenario: Identity passphrase from env var
**Given** CHITA_KEYSTORE_PASS="envpass" set
**When** running `chita identity generate --name ci-user` (no --passphrase)
**Then** encrypts with "envpass"
**And** no TTY prompt appears
**And** subsequent `chita commit` uses "ci-user" without prompt

### Scenario: Config get/set global and local
**Given** fresh repo
**When** running `chita config set user.name "Alice" --global`
**Then** writes to ~/.chita/config.toml
**And** running `chita config get user.name --global`
**Then** outputs "Alice"
**And** running `chita config set core.editor "vim" --local`
**Then** writes to .chita/config.toml

### Scenario: JSON output format
**Given** repo with 2 commits
**When** running `chita log --json`
**Then** outputs JSON array of commit objects with fields: id, tree_id, parent_ids, author, committer, message, signature
**And** running `chita status --json`
**Then** outputs JSON object with staged, unstaged, untracked arrays

### Scenario: Porcelain output for scripting
**Given** repo with staged, unstaged, untracked files
**When** running `chita status --porcelain`
**Then** outputs stable format: "A  staged.txt\n M modified.txt\n?? untracked.txt"
**And** format documented and versioned

### Scenario: Repository discovery from subdirectory
**Given** repo at /project/.chita/, user in /project/src/deep
**When** running `chita status`
**Then** finds .chita/ by walking up
**And** operates on correct repository

### Scenario: Invalid config key rejected
**When** running `chita config set unknown.key "value"`
**Then** exits with code 2
**And** stderr: "error: unknown config key 'unknown.key'. Valid keys: user.name, user.email, core.editor, ..."

### Scenario: Not a repository error
**Given** directory without .chita/
**When** running `chita status`
**Then** exits with code 127
**And** stderr: "fatal: not a chita repository (or any parent up to mount point)"

### Scenario: Command completion
**When** running `chita completion bash`
**Then** outputs bash completion script
**And** sourcing it enables tab completion for all subcommands and flags

## Data Models

```rust
use clap::{Parser, Subcommand, Args};
use chita_core::{ChitaConfig, ChitaError, ObjectId, CommitId, AuthorInfo, Signature};

#[derive(Parser)]
#[command(name = "chita", version, about = "Chita distributed version control")]
pub struct Cli {
    #[command(subcommand)]
    command: Command,

    // Global flags
    #[arg(long, global = true)]
    json: bool,

    #[arg(long, global = true)]
    porcelain: bool,

    #[arg(long, global = true)]
    no_color: bool,

    #[arg(long, global = true, value_name = "PATH")]
    repo: Option<PathBuf>,

    #[arg(long, global = true, value_name = "FILE")]
    config: Option<PathBuf>,
}

#[derive(Subcommand)]
pub enum Command {
    Init(InitArgs),
    Add(AddArgs),
    Commit(CommitArgs),
    Status(StatusArgs),
    Log(LogArgs),
    Show(ShowArgs),
    Identity(IdentityCommand),
    Config(ConfigCommand),
    Completion(CompletionArgs),
}

#[derive(Args)]
pub struct InitArgs {
    #[arg(long, value_name = "PATH")]
    path: Option<PathBuf>,
    #[arg(long)]
    bare: bool,
}

#[derive(Args)]
pub struct AddArgs {
    #[arg(value_name = "PATHSPEC", num_args = 1..)]
    pathspecs: Vec<String>,
}

#[derive(Args)]
pub struct CommitArgs {
    #[arg(short, long, value_name = "MESSAGE")]
    message: Option<String>,
    #[arg(long, value_name = "NAME <EMAIL>")]
    author: Option<String>,
    #[arg(long)]
    sign: bool,
}

#[derive(Args)]
pub struct StatusArgs {
    #[arg(short, long)]
    short: bool,
    #[arg(long)]
    porcelain: bool,
}

#[derive(Args)]
pub struct LogArgs {
    #[arg(long)]
    oneline: bool,
    #[arg(long)]
    graph: bool,
    #[arg(short = 'n', long, value_name = "COUNT")]
    limit: Option<usize>,
    #[arg(long, value_name = "DATE")]
    since: Option<String>,
    #[arg(long, value_name = "DATE")]
    until: Option<String>,
    #[arg(value_name = "REVISION_RANGE")]
    revision_range: Option<String>,
}

#[derive(Args)]
pub struct ShowArgs {
    #[arg(value_name = "REVISION[:PATH]")]
    target: String,
    #[arg(long, value_name = "FORMAT")]
    format: Option<String>,
}

#[derive(Subcommand)]
pub enum IdentityCommand {
    Generate { 
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        passphrase: Option<String>,
    },
    List,
    Use { name: String },
    Export { 
        name: String,
        #[arg(long)]
        pem: bool,
        #[arg(long, value_name = "FILE")]
        output: Option<PathBuf>,
    },
    Import { 
        file: PathBuf,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        passphrase: Option<String>,
    },
    Delete { 
        name: String,
        #[arg(long)]
        force: bool,
    },
}

#[derive(Subcommand)]
pub enum ConfigCommand {
    Get { 
        key: String,
        #[arg(long, conflicts_with = "local")]
        global: bool,
        #[arg(long, conflicts_with = "global")]
        local: bool,
    },
    Set { 
        key: String,
        value: String,
        #[arg(long, conflicts_with = "local")]
        global: bool,
        #[arg(long, conflicts_with = "global")]
        local: bool,
    },
}

#[derive(Args)]
pub struct CompletionArgs {
    #[arg(value_enum)]
    shell: Shell,
}

#[derive(clap::ValueEnum, Clone)]
pub enum Shell {
    Bash,
    Zsh,
    Fish,
    PowerShell,
    Elvish,
}

// Output formatting
#[derive(Debug, Serialize)]
pub struct LogOutput {
    commits: Vec<CommitSummary>,
}

#[derive(Debug, Serialize)]
pub struct CommitSummary {
    id: String,              // full ObjectId hex
    short_id: String,        // first 12 chars
    tree_id: String,
    parent_ids: Vec<String>,
    author: AuthorInfo,
    committer: AuthorInfo,
    message: String,
    signature: Option<Signature>,
}

#[derive(Debug, Serialize)]
pub struct StatusOutput {
    staged: Vec<StatusEntry>,
    unstaged: Vec<StatusEntry>,
    untracked: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct StatusEntry {
    path: String,
    index_status: char,  // 'A', 'M', 'D', 'R', 'C'
    worktree_status: char,
    object_id: Option<String>,
}

pub enum OutputFormat {
    Human,
    Json,
    Porcelain,
}

pub fn format_output<T: Serialize>(data: &T, format: OutputFormat) -> Result<String> {
    match format {
        OutputFormat::Human => format_human(data),
        OutputFormat::Json => serde_json::to_string_pretty(data),
        OutputFormat::Porcelain => format_porcelain(data),
    }
}
```

## API / Interface

```rust
// Main entry point
pub fn run(args: Vec<String>) -> Result<ExitCode> {
    let cli = Cli::parse_from(args);
    let format = if cli.json { OutputFormat::Json }
                 else if cli.porcelain { OutputFormat::Porcelain }
                 else { OutputFormat::Human };
    
    let repo_path = cli.repo.or_else(discover_repo)?;
    let config = load_config(&repo_path, cli.config.as_deref())?;
    
    match cli.command {
        Command::Init(args) => cmd_init(args, format),
        Command::Add(args) => cmd_add(args, &repo_path, format),
        Command::Commit(args) => cmd_commit(args, &repo_path, &config, format),
        Command::Status(args) => cmd_status(args, &repo_path, format),
        Command::Log(args) => cmd_log(args, &repo_path, format),
        Command::Show(args) => cmd_show(args, &repo_path, format),
        Command::Identity(cmd) => cmd_identity(cmd, &config, format),
        Command::Config(cmd) => cmd_config(cmd, &repo_path, &config, format),
        Command::Completion(args) => cmd_completion(args),
    }
}

// Command handlers (return formatted output string)
fn cmd_init(args: InitArgs, format: OutputFormat) -> Result<String>;
fn cmd_add(args: AddArgs, repo: &Path, format: OutputFormat) -> Result<String>;
fn cmd_commit(args: CommitArgs, repo: &Path, config: &ChitaConfig, format: OutputFormat) -> Result<String>;
fn cmd_status(args: StatusArgs, repo: &Path, format: OutputFormat) -> Result<String>;
fn cmd_log(args: LogArgs, repo: &Path, format: OutputFormat) -> Result<String>;
fn cmd_show(args: ShowArgs, repo: &Path, format: OutputFormat) -> Result<String>;
fn cmd_identity(cmd: IdentityCommand, config: &ChitaConfig, format: OutputFormat) -> Result<String>;
fn cmd_config(cmd: ConfigCommand, repo: &Path, config: &mut ChitaConfig, format: OutputFormat) -> Result<String>;
fn cmd_completion(args: CompletionArgs) -> Result<String>;

// Repository discovery
pub fn discover_repo() -> Result<PathBuf> {
    // Walk up from CWD finding .chita/ directory
}

// Config loading with precedence: local > global > defaults
pub fn load_config(repo: &Path, explicit_config: Option<&Path>) -> Result<ChitaConfig>;

// Identity passphrase resolution
pub fn resolve_passphrase(cli_passphrase: Option<&str>) -> Result<String> {
    // 1. --passphrase flag
    // 2. CHITA_KEYSTORE_PASS env var
    // 3. TTY prompt via rpassword
}
```

## Error Cases

| Error | Trigger | Exit Code | Handling |
|-------|---------|-----------|----------|
| NotARepository | No .chita/ found walking up from CWD | 127 | Print "fatal: not a chita repository", suggest `chita init` |
| ConfigKeyUnknown | Unknown key in config get/set | 2 | Print valid keys list, suggest `chita config --help` |
| IdentityNotFound | identity use/delete/export for non-existent name | 1 | Print "identity 'name' not found", suggest `chita identity list` |
| IdentityAlreadyExists | identity generate with existing name | 1 | Print "identity 'name' already exists", suggest --force or different name |
| PassphraseRequired | Keystore operation needs passphrase but none available | 1 | Print "passphrase required: set CHITA_KEYSTORE_PASS or use --passphrase" |
| InvalidRevision | show/log with non-existent revision | 1 | Print "revision 'abc' not found", suggest `chita log` |
| WorkingTreeDirty | commit with unstaged changes (no --all) | 1 | Print "working tree has unstaged changes", suggest `chita add` or `chita commit -a` |
| NothingToCommit | commit with empty index | 1 | Print "nothing to commit, working tree clean" |
| IoError | File/permission errors | 1 | Wrap with path context, print actionable message |
| SerializationError | JSON output serialization failure | 1 | Print internal error, suggest bug report |

## Acceptance Criteria

- [ ] REQ-CLI-001 to REQ-CLI-020: All commands implemented and wired
- [ ] NFR-CLI-001: Startup latency <200ms (measured via hyperfine)
- [ ] NFR-CLI-002: Colored output works, respects NO_COLOR/TERM=dumb
- [ ] NFR-CLI-003: JSON output validated against schema, consistent ordering
- [ ] NFR-CLI-004: Porcelain format documented in docs/cli-porcelain.md
- [ ] NFR-CLI-005: Error messages include suggestions (verified by integration tests)
- [ ] NFR-CLI-006: Exit codes match spec (tested via bats/shell tests)
- [ ] NFR-CLI-007: SIGINT handler cleans up (tested with signal injection)
- [ ] NFR-CLI-008: `chita --help` and `chita <cmd> --help` comprehensive
- [ ] Integration tests: `tests/cli_integration.rs` covers all commands end-to-end
- [ ] Integration test: init → add → commit → status → log → show round-trip
- [ ] Integration test: identity generate → list → use → commit signs correctly
- [ ] Integration test: config get/set global/local precedence
- [ ] Integration test: JSON and porcelain output parsing stability
- [ ] Property test: CLI output format round-trip (parse own porcelain)
- [ ] Shell completion test: generated script loads without errors