//! `xpm kavrion` namespace arguments.

/// Kavrion policy, profile, provider and module diagnostics.
#[derive(Debug, clap::Args)]
pub struct KavrionArgs {
    #[command(subcommand)]
    pub command: KavrionCommand,
}

#[derive(Debug, clap::Subcommand)]
pub enum KavrionCommand {
    /// Show the active profile, policy, provider, modules and protected packages.
    Status {
        /// Emit a single JSON object.
        #[arg(long)]
        json: bool,
    },

    /// Show or change the active Kavrion profile.
    Profile {
        /// Profile to activate; omit to query the active profile.
        name: Option<String>,

        /// Print the change without writing `/etc/kavrion/profile`.
        #[arg(long)]
        dry_run: bool,

        /// Emit a single JSON object.
        #[arg(long)]
        json: bool,
    },

    /// Inspect the installed kernel policy.
    Policy {
        #[command(subcommand)]
        action: Option<PolicyCommand>,
    },

    /// List, validate and index installed Kavrion modules.
    Modules {
        #[command(subcommand)]
        action: Option<ModulesCommand>,
    },

    /// Show the `linux` provider mapping and blocked kernels.
    Providers {
        /// Emit a single JSON object.
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, clap::Subcommand)]
pub enum PolicyCommand {
    /// Print the policy summary or the full policy as JSON.
    Show {
        /// Emit the full policy as JSON.
        #[arg(long)]
        json: bool,
    },

    /// Load and validate the policy; exits non-zero when it is invalid.
    Check {
        /// Emit a single JSON object.
        #[arg(long)]
        json: bool,
    },

    /// List profiles and rules.
    Rules {
        /// Emit profiles and rules as JSON.
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, clap::Subcommand)]
pub enum ModulesCommand {
    /// List installed modules and their validation status.
    List {
        /// Emit a JSON array.
        #[arg(long)]
        json: bool,
    },

    /// Regenerate `modules.dep` atomically.
    Index {
        /// Emit a single JSON object.
        #[arg(long)]
        json: bool,
    },

    /// Validate module metadata, kernel and ABI; exits non-zero on issues.
    Check {
        /// Emit a single JSON object.
        #[arg(long)]
        json: bool,
    },
}
