//! System upgrade planning and execution.

use super::*;

/// Local-database metadata recorded for every package installed in a run.
struct UpgradePlanItem {
    repo: Repository,
    entry: RepoEntry,
    local_version: String,
    is_new: bool,
    replaced: Option<(String, String, InstallReason)>,
}

mod execute;
mod plan;

pub(super) struct UpgradePlan {
    items: Vec<UpgradePlanItem>,
    removed_upgrade_names: Vec<String>,
    assumed: Vec<PackageCandidate>,
}

pub(super) fn cmd_upgrade(
    config: &XpmConfig,
    args: &cli::UpgradeArgs,
    no_confirm: bool,
) -> Result<()> {
    reconcile_transactions(config)?;
    println!(":: Starting full system upgrade...");
    if !args.ignore.is_empty() {
        println!("   ignoring: {}", args.ignore.join(", "));
    }

    // Always refresh sync databases first (equivalent to pacman -Syu behavior).
    // `upgrade` only needs `<repo>.db`; the much larger `.files` database is
    // fetched on demand by `xpm sync`/`xpm -Fy` or file queries.
    cmd_sync_with_options(config, &cli::SyncArgs { force: false }, false)?;

    let local_db_dir = config.options.db_path.join("local");
    let snapshot = InstalledSnapshot::load_for_upgrade(&local_db_dir)?;

    let Some(plan) = plan::build(config, args, no_confirm, &snapshot)? else {
        return Ok(());
    };
    if args.print {
        return Ok(());
    }

    confirm_action(":: Proceed with upgrade? [y/N] ", no_confirm)?;
    execute::run(config, args, plan)
}
