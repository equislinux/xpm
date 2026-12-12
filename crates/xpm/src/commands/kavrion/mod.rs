//! `xpm kavrion` — diagnostics for the Kavrion kernel policy, profile, module
//! tree and kernel provider.
//!
//! These commands only read local data. `profile` is the only mutating
//! operation and writes `/etc/kavrion/profile` atomically under the configured
//! root; `modules index` regenerates `modules.dep` without running external
//! tools.

mod modules;
mod policy;
mod profile;
mod providers;
mod status;

use std::path::Path;

use anyhow::{Context, Result};

use crate::cli::{KavrionArgs, KavrionCommand, ModulesCommand, PolicyCommand};
use xpm_core::kernel_policy::{KernelPolicy, LoadedPolicy};
use xpm_core::XpmConfig;

pub(super) fn cmd_kavrion(config: &XpmConfig, args: &KavrionArgs) -> Result<()> {
    match &args.command {
        KavrionCommand::Status { json } => status::run(config, *json),
        KavrionCommand::Profile {
            name,
            dry_run,
            json,
        } => profile::run(config, name.as_deref(), *dry_run, *json),
        KavrionCommand::Policy { action } => match action {
            None => policy::show(config, false),
            Some(PolicyCommand::Show { json }) => policy::show(config, *json),
            Some(PolicyCommand::Check { json }) => policy::check(config, *json),
            Some(PolicyCommand::Rules { json }) => policy::rules(config, *json),
        },
        KavrionCommand::Modules { action } => match action {
            None => modules::list(config, false),
            Some(ModulesCommand::List { json }) => modules::list(config, *json),
            Some(ModulesCommand::Index { json }) => modules::index(config, *json),
            Some(ModulesCommand::Check { json }) => modules::check(config, *json),
        },
        KavrionCommand::Providers { json } => providers::run(config, *json),
    }
}

/// Loads the policy with the configured root as the filesystem root.
pub(super) fn load_policy(root: &Path) -> Result<LoadedPolicy> {
    KernelPolicy::load_with_root(root).context("kernel policy")
}

/// Pretty-prints one JSON object.
pub(super) fn print_json(value: &serde_json::Value) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

/// Path relative to a base directory, falling back to the full path.
pub(super) fn relative(base: &Path, path: &Path) -> String {
    path.strip_prefix(base)
        .unwrap_or(path)
        .display()
        .to_string()
}
