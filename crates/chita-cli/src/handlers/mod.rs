//! Command handlers

pub mod activity;
pub mod add;
pub mod addons;
pub mod actions;
pub mod branch;
pub mod checkout;
pub mod reset;
pub mod stash;
pub mod rebase;
pub mod policy;
pub mod commit;
pub mod completion;
pub mod config;
pub mod identity;
pub mod init;
pub mod log;
pub mod network;
pub mod pr;
pub mod issue;
pub mod clone;
pub mod show;
pub mod status;
pub mod sync;
pub mod trust;
pub mod workspace;

pub use crate::cli::OutputFormat;
pub use add::cmd_add;
pub use add::cmd_add_async;
pub use branch::cmd_branch_async;
pub use checkout::cmd_checkout_async;
pub use reset::cmd_reset_async;
pub use stash::cmd_stash_async;
pub use rebase::cmd_rebase_async;
pub use commit::cmd_commit;
pub use commit::cmd_commit_async;
pub use completion::cmd_completion;
pub use config::cmd_config;
pub use identity::cmd_identity;
pub use identity::cmd_identity_async;
pub use init::cmd_init;
pub use init::cmd_init_async;
pub use log::cmd_log;
pub use log::cmd_log_async;
pub use network::cmd_network_connect_async;
pub use network::cmd_network_setup_async;
pub use network::cmd_network_invite_async;
pub use pr::cmd_pr;
pub use issue::cmd_issue;
pub use clone::cmd_clone_async;
pub use show::cmd_show;
pub use show::cmd_show_async;
pub use status::cmd_status;
pub use status::cmd_status_async;
pub use sync::cmd_sync_async;
pub use trust::cmd_trust_async;
pub use actions::cmd_actions_async;
pub use workspace::cmd_workspace;

pub fn block_on<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("failed to create CLI command runtime")
        .block_on(future)
}
