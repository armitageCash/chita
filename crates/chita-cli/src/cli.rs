//! CLI argument parsing using clap

use clap::{Args, Parser, Subcommand, ValueEnum};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Parser, Debug, Clone)]
#[command(name = "chita", version, about = "Chita - Distributed version control platform", long_about = None)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,

    // Global flags
    #[arg(long, global = true, help = "Output in JSON format")]
    pub json: bool,

    #[arg(
        long,
        global = true,
        help = "Output in machine-parseable porcelain format"
    )]
    pub porcelain: bool,

    #[arg(long, global = true, help = "Disable colored output")]
    pub no_color: bool,

    #[arg(
        long,
        global = true,
        value_name = "PATH",
        help = "Path to repository root"
    )]
    pub repo: Option<PathBuf>,

    #[arg(
        long,
        global = true,
        value_name = "FILE",
        help = "Path to explicit config file"
    )]
    pub config: Option<PathBuf>,

    #[arg(long, global = true, help = "Launch the local Chita Admin dashboard")]
    pub dashboard: bool,
}

#[derive(Parser, Debug, Clone)]
#[command(
    name = "chita",
    version,
    about = "Chita - Distributed version Control Admin"
)]
pub struct DashboardCli {
    #[arg(long, required = true, help = "Launch the local Chita Admin dashboard")]
    pub dashboard: bool,

    #[arg(
        long,
        value_name = "PATH",
        help = "Repository path (default: discover from current directory)"
    )]
    pub repo: Option<PathBuf>,
}

#[derive(Subcommand, Debug, Clone)]
pub enum Command {
    /// Initialize a new repository
    Init(InitArgs),

    /// Clone a repository over private P2P (chita://peerId@ip:port[/name])
    Clone(CloneArgs),

    /// Add files to staging area
    Add(AddArgs),

    /// Commit staged changes
    Commit(CommitArgs),

    /// Show working tree status
    Status(StatusArgs),

    /// Show commit history
    Log(LogArgs),

    /// Show commit, tree, or blob details
    Show(ShowArgs),

    /// Manage identities
    Identity {
        #[command(subcommand)]
        command: IdentityCommand,
    },

    /// Get or set configuration
    Config {
        #[command(subcommand)]
        command: ConfigCommand,
    },

    /// Connect to configured private NetBird peers
    Network {
        #[command(subcommand)]
        command: NetworkCommand,
    },

    /// Sync objects and refs with configured private peers
    Sync(SyncArgs),

    /// Manage trusted peers for P2P sync
    Trust {
        #[command(subcommand)]
        command: TrustCommand,
    },

    /// Manage pull requests
    Pr {
        #[command(subcommand)]
        command: PrCommand,
    },

    /// Manage issues
    Issue {
        #[command(subcommand)]
        command: IssueCommand,
    },

    /// List, create, or delete branches
    Branch {
        #[command(subcommand)]
        command: Option<BranchCommand>,
    },

    /// Switch branches or restore working tree
    Checkout(CheckoutArgs),

    /// Reset current HEAD to a specified state
    Reset(ResetArgs),

    /// Stash local changes
    Stash {
        #[command(subcommand)]
        command: StashCommand,
    },

    /// Rebase current branch onto upstream (MVP: local/unpublished, no interactive)
    Rebase(RebaseArgs),

    /// Local CI/CD actions (workflows + runs)
    Actions {
        #[command(subcommand)]
        command: ActionsCommand,
    },

    /// Workspace: manage multiple repos (organization/projects view)
    Workspace {
        #[command(subcommand)]
        command: WorkspaceCommand,
    },

    /// Generate shell completion scripts
    Completion(CompletionArgs),
}

#[derive(Args, Debug, Clone)]
pub struct InitArgs {
    #[arg(
        long,
        value_name = "PATH",
        help = "Repository path (default: current directory)"
    )]
    pub path: Option<PathBuf>,

    #[arg(long, help = "Create a bare repository")]
    pub bare: bool,
}

#[derive(Args, Debug, Clone)]
pub struct CloneArgs {
    /// Source repository URL (chita://<peerId>@<ip>:<port>[/name])
    #[arg(value_name = "URL")]
    pub url: String,

    /// Target directory (default: repo name from URL)
    #[arg(value_name = "PATH")]
    pub path: Option<PathBuf>,

    /// Branch to checkout after clone (default: main)
    #[arg(long, default_value = "main", value_name = "BRANCH")]
    pub branch: String,
}

#[derive(Args, Debug, Clone)]
pub struct AddArgs {
    #[arg(value_name = "PATHSPEC", num_args = 1.., required = true, help = "Files or directories to add")]
    pub pathspecs: Vec<String>,
}

#[derive(Args, Debug, Clone)]
pub struct CommitArgs {
    #[arg(
        short,
        long,
        value_name = "MESSAGE",
        required = true,
        help = "Commit message"
    )]
    pub message: Option<String>,

    #[arg(long, value_name = "NAME <EMAIL>", help = "Author name and email")]
    pub author: Option<String>,

    #[arg(long, help = "Sign commit with current identity")]
    pub sign: bool,
}

#[derive(Args, Debug, Clone)]
pub struct StatusArgs {
    #[arg(short, long, help = "Short format")]
    pub short: bool,

    #[arg(long, help = "Porcelain format (machine-parseable)")]
    pub porcelain: bool,
}

#[derive(Args, Debug, Clone)]
pub struct LogArgs {
    #[arg(long, help = "One-line format")]
    pub oneline: bool,

    #[arg(long, help = "Show ASCII graph")]
    pub graph: bool,

    #[arg(
        short = 'n',
        long,
        value_name = "COUNT",
        help = "Limit number of commits"
    )]
    pub limit: Option<usize>,

    #[arg(long, value_name = "DATE", help = "Show commits since date")]
    pub since: Option<String>,

    #[arg(long, value_name = "DATE", help = "Show commits until date")]
    pub until: Option<String>,

    #[arg(
        value_name = "REVISION_RANGE",
        help = "Revision range (e.g., HEAD~5..HEAD)"
    )]
    pub revision_range: Option<String>,
}

#[derive(Args, Debug, Clone)]
pub struct ShowArgs {
    #[arg(
        value_name = "REVISION[:PATH]",
        help = "Revision to show, optionally with path"
    )]
    pub target: String,

    #[arg(long, value_name = "FORMAT", help = "Output format (raw, pretty)")]
    pub format: Option<String>,
}

#[derive(Subcommand, Debug, Clone)]
pub enum IdentityCommand {
    /// Generate a new identity
    Generate {
        #[arg(long, help = "Identity name")]
        name: Option<String>,

        #[arg(long, help = "Passphrase for encrypting private key")]
        passphrase: Option<String>,
    },

    /// List all identities
    List,

    /// Set default identity for commits
    Use {
        #[arg(help = "Identity name")]
        name: String,
    },

    /// Export an identity's public or private key
    Export {
        #[arg(help = "Identity name")]
        name: String,

        #[arg(long, help = "Export private key in PEM format")]
        pem: bool,

        #[arg(long, value_name = "FILE", help = "Output file (default: stdout)")]
        output: Option<PathBuf>,
    },

    /// Import an identity from file
    Import {
        #[arg(value_name = "FILE", help = "Key file to import")]
        file: PathBuf,

        #[arg(long, help = "Identity name")]
        name: Option<String>,

        #[arg(long, help = "Passphrase for decrypting private key")]
        passphrase: Option<String>,
    },

    /// Delete an identity
    Delete {
        #[arg(help = "Identity name")]
        name: String,

        #[arg(long, help = "Force deletion without confirmation")]
        force: bool,
    },
}

#[derive(Subcommand, Debug, Clone)]
pub enum NetworkCommand {
    /// Listen and connect only to configured private bootstrap peers
    Connect,

    /// Configure local listen address (auto-detect NetBird IP if omitted)
    Setup {
        /// IP to listen on (default: auto-detect NetBird 100.64.0.0/10)
        #[arg(long, value_name = "IP")]
        ip: Option<String>,
        /// TCP port to listen on
        #[arg(long, value_name = "PORT", default_value_t = 45100)]
        port: u16,
    },

    /// Print shareable chita:// invite URL for this repo
    Invite {
        /// Generate a one-time invite token (pre-authorizes the next peer that uses it)
        #[arg(long, help = "Generate a one-time invite token and embed it in the URL")]
        one_time: bool,
    },
}

#[derive(Subcommand, Debug, Clone)]
pub enum PrCommand {
    /// Open a pull request
    Create {
        #[arg(long, value_name = "TITLE", help = "Pull request title")]
        title: String,

        #[arg(long, value_name = "BRANCH", help = "Source branch")]
        source: String,

        #[arg(long, value_name = "BRANCH", help = "Target branch")]
        target: String,

        #[arg(
            long,
            value_name = "TEXT",
            default_value = "",
            help = "Pull request description"
        )]
        description: String,
    },

    /// List pull requests
    List,
}

#[derive(Subcommand, Debug, Clone)]
pub enum IssueCommand {
    /// Create an issue
    Create {
        #[arg(long, value_name = "TITLE", help = "Issue title")]
        title: String,

        #[arg(long, value_name = "TEXT", default_value = "", help = "Issue body")]
        body: String,

        #[arg(long, value_name = "LABEL", help = "Label (repeatable)")]
        label: Vec<String>,

        #[arg(long, value_name = "NAME", help = "Assignee")]
        assignee: Option<String>,
    },

    /// List issues
    List,

    /// Show issue details
    Show {
        #[arg(value_name = "ID")]
        id: String,
    },

    /// Update issue title/body
    Edit {
        #[arg(value_name = "ID")]
        id: String,
        #[arg(long, value_name = "TITLE")]
        title: Option<String>,
        #[arg(long, value_name = "TEXT")]
        body: Option<String>,
    },

    /// Set assignee (empty string clears)
    Assign {
        #[arg(value_name = "ID")]
        id: String,
        #[arg(long, value_name = "NAME")]
        assignee: Option<String>,
    },

    /// Set labels (replaces labels)
    Label {
        #[arg(value_name = "ID")]
        id: String,
        #[arg(long = "label", value_name = "LABEL", help = "Label (repeatable)")]
        labels: Vec<String>,
    },

    /// Close an issue
    Close {
        #[arg(value_name = "ID")]
        id: String,
    },

    /// Reopen an issue
    Reopen {
        #[arg(value_name = "ID")]
        id: String,
    },
}

#[derive(Subcommand, Debug, Clone)]
pub enum BranchCommand {
    /// Create a new branch
    Create {
        #[arg(value_name = "NAME", help = "Branch name")]
        name: String,

        #[arg(long, value_name = "REV", help = "Start point (commit id or branch)")]
        from: Option<String>,
    },

    /// Delete a branch
    Delete {
        #[arg(value_name = "NAME", help = "Branch name")]
        name: String,

        #[arg(long, help = "Force deletion")]
        force: bool,
    },

    /// List branches
    List,
}

#[derive(Args, Debug, Clone)]
pub struct CheckoutArgs {
    #[arg(value_name = "TARGET", help = "Branch name or commit id")]
    pub target: String,

    #[arg(long, help = "Force checkout even with local changes")]
    pub force: bool,
}

#[derive(Args, Debug, Clone)]
pub struct ResetArgs {
    /// Target revision (default: HEAD)
    #[arg(value_name = "REV", default_value = "HEAD")]
    pub target: String,

    /// Keep index and working tree (move HEAD only)
    #[arg(long, conflicts_with_all = ["mixed", "hard"])]
    pub soft: bool,

    /// Reset index but keep working tree (default)
    #[arg(long, conflicts_with_all = ["soft", "hard"])]
    pub mixed: bool,

    /// Reset index and working tree
    #[arg(long, conflicts_with_all = ["soft", "mixed"])]
    pub hard: bool,
}

#[derive(Args, Debug, Clone)]
pub struct RebaseArgs {
    /// Upstream branch/commit (omit when using --continue/--abort)
    #[arg(value_name = "UPSTREAM")]
    pub upstream: Option<String>,

    /// Continue an in-progress rebase
    #[arg(long)]
    pub continue_rebase: bool,

    /// Abort an in-progress rebase
    #[arg(long)]
    pub abort: bool,
}

#[derive(Subcommand, Debug, Clone)]
pub enum StashCommand {
    /// Save local changes to stash
    Push {
        #[arg(short, long, help = "Message")]
        message: Option<String>,
        #[arg(long, help = "Also stash untracked files")]
        include_untracked: bool,
    },
    /// List stashes
    List,
    /// Show stash summary
    Show {
        #[arg(value_name = "INDEX", default_value_t = 0)]
        index: usize,
    },
    /// Apply stash (keep it)
    Apply {
        #[arg(value_name = "INDEX", default_value_t = 0)]
        index: usize,
    },
    /// Apply and drop stash
    Pop {
        #[arg(value_name = "INDEX", default_value_t = 0)]
        index: usize,
    },
    /// Drop stash
    Drop {
        #[arg(value_name = "INDEX", default_value_t = 0)]
        index: usize,
    },
}


#[derive(Args, Debug, Clone)]
pub struct SyncArgs {
    /// Only list remote refs, do not fetch objects
    #[arg(long, help = "List remote refs without fetching objects")]
    pub list_only: bool,

    /// Overall timeout in seconds (default: 20)
    #[arg(long, default_value_t = 20, help = "Overall timeout in seconds")]
    pub timeout_secs: u64,

    /// One-time invite token (from chita://...?token=...)
    #[arg(long, value_name = "TOKEN", help = "One-time invite token for pre-authorization")]
    pub token: Option<String>,
}

#[derive(Subcommand, Debug, Clone)]
pub enum TrustCommand {
    /// List trusted peer IDs
    List,
    /// Add a trusted peer ID (libp2p PeerId)
    Add {
        #[arg(value_name = "PEER_ID")]
        peer_id: String,
    },
    /// Remove a trusted peer ID
    Remove {
        #[arg(value_name = "PEER_ID")]
        peer_id: String,
    },
    /// Show local transport peer ID for the default identity
    Local,
}

#[derive(Subcommand, Debug, Clone)]
pub enum ActionsCommand {
    /// List workflows in .chita/workflows
    List,
    /// List recorded action runs
    Runs,
    /// Run a workflow manually (docker runner)
    Run {
        /// Workflow name (file stem in .chita/workflows)
        #[arg(value_name = "WORKFLOW")]
        workflow: String,
    },
}

#[derive(Subcommand, Debug, Clone)]
pub enum WorkspaceCommand {
    /// List registered repos
    List,
    /// Register a repo path
    Add {
        #[arg(value_name = "PATH")]
        path: String,
        #[arg(long)]
        name: Option<String>,
    },
    /// Remove a repo from workspace registry
    Remove {
        #[arg(value_name = "PATH")]
        path: String,
    },
    /// Archive a repo
    Archive {
        #[arg(value_name = "PATH")]
        path: String,
    },
    /// Unarchive a repo
    Unarchive {
        #[arg(value_name = "PATH")]
        path: String,
    },
}

#[derive(Subcommand, Debug, Clone)]
pub enum ConfigCommand {
    /// Get a configuration value
    Get {
        #[arg(help = "Configuration key")]
        key: String,

        #[arg(long, conflicts_with = "local", help = "Read from global config")]
        global: bool,

        #[arg(long, conflicts_with = "global", help = "Read from local config")]
        local: bool,
    },

    /// Set a configuration value
    Set {
        #[arg(help = "Configuration key")]
        key: String,

        #[arg(help = "Configuration value")]
        value: String,

        #[arg(long, conflicts_with = "local", help = "Write to global config")]
        global: bool,

        #[arg(long, conflicts_with = "global", help = "Write to local config")]
        local: bool,
    },
}

#[derive(Args, Debug, Clone)]
pub struct CompletionArgs {
    #[arg(value_enum, help = "Shell to generate completion for")]
    pub shell: Shell,
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    Bash,
    Zsh,
    Fish,
    #[value(name = "powershell")]
    PowerShell,
    Elvish,
}

// Output formatting types
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFormat {
    Human,
    Json,
    Porcelain,
}

impl Cli {
    /// Determine output format from CLI flags
    pub fn output_format(&self) -> OutputFormat {
        if self.json {
            OutputFormat::Json
        } else if self.porcelain {
            OutputFormat::Porcelain
        } else {
            OutputFormat::Human
        }
    }
}

/// Determine output format from CLI (for testing)
pub fn output_format_from_cli(cli: &Cli) -> OutputFormat {
    cli.output_format()
}

/// Commit summary for log/show output
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitSummary {
    pub id: String,
    pub short_id: String,
    pub tree_id: String,
    pub parent_ids: Vec<String>,
    pub author: AuthorInfo,
    pub committer: AuthorInfo,
    pub message: String,
    pub signature: Option<Signature>,
}

/// Author/committer information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthorInfo {
    pub name: String,
    pub email: String,
    pub timestamp: i64,
    pub timezone: String,
}

/// GPG/SSH signature
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Signature {
    pub algorithm: String,
    pub public_key: String,
    pub signature: String,
}

/// Status output for status command
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusOutput {
    pub staged: Vec<StatusEntry>,
    pub unstaged: Vec<StatusEntry>,
    pub untracked: Vec<String>,
}

/// Individual status entry
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusEntry {
    pub path: String,
    pub index_status: char,
    pub worktree_status: char,
    pub object_id: Option<String>,
}

/// Log output containing multiple commits
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogOutput {
    pub commits: Vec<CommitSummary>,
}

/// Tree entry for show command
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TreeEntry {
    pub mode: u32,
    pub object_type: String,
    pub id: String,
    pub path: String,
}

/// Show command output (commit, tree, or blob)
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ShowOutput {
    Commit(CommitSummary),
    Tree { entries: Vec<TreeEntry> },
    Blob { content: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_output_format_from_cli_json() {
        let cli = Cli {
            command: Command::Status(StatusArgs {
                short: false,
                porcelain: false,
            }),
            json: true,
            porcelain: false,
            no_color: false,
            repo: None,
            config: None,
            dashboard: false,
        };
        assert_eq!(output_format_from_cli(&cli), OutputFormat::Json);
    }

    #[test]
    fn test_output_format_from_cli_porcelain() {
        let cli = Cli {
            command: Command::Status(StatusArgs {
                short: false,
                porcelain: false,
            }),
            json: false,
            porcelain: true,
            no_color: false,
            repo: None,
            config: None,
            dashboard: false,
        };
        assert_eq!(output_format_from_cli(&cli), OutputFormat::Porcelain);
    }

    #[test]
    fn test_output_format_from_cli_human() {
        let cli = Cli {
            command: Command::Status(StatusArgs {
                short: false,
                porcelain: false,
            }),
            json: false,
            porcelain: false,
            no_color: false,
            repo: None,
            config: None,
            dashboard: false,
        };
        assert_eq!(output_format_from_cli(&cli), OutputFormat::Human);
    }
}
