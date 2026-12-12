//! Transaction orchestration shared by install, upgrade, remove and rollback.

use super::*;
use std::process::Command;

pub(super) fn journal_dir(config: &XpmConfig) -> PathBuf {
    config.options.db_path.join("journal")
}

/// Reconciles interrupted journals before a command reads the local database.
///
/// The transaction lock is held only for the duration of the recovery pass so
/// planning still happens through the normal database readers.
pub(super) fn reconcile_transactions(config: &XpmConfig) -> Result<()> {
    let lock = FileLock::acquire(&config.options.db_path.join("transaction.lock"))
        .context("failed to lock the database for recovery")?;
    let outcome =
        xpm_core::journal::reconcile_running(&config.options.db_path, &config.options.cache_dir);
    drop(lock);
    report_recovery(outcome);
    Ok(())
}

/// Creates a transaction and reconciles any interrupted journal first.
///
/// The transaction lock is held while the recovery pass runs, so no other xpm
/// process can observe or modify the local database in between.
pub(super) fn open_transaction(config: &XpmConfig) -> Result<Transaction> {
    let local_db_dir = config.options.db_path.join("local");
    let tx = Transaction::new(config.options.root_dir.clone(), local_db_dir)
        .context("failed to create transaction")?;

    let outcome =
        xpm_core::journal::reconcile_running(&config.options.db_path, &config.options.cache_dir);
    report_recovery(outcome);

    Ok(tx)
}

fn report_recovery(outcome: xpm_core::XpmResult<xpm_core::journal::RecoveryReport>) {
    match outcome {
        Ok(report) => {
            if !report.reconciled.is_empty() {
                println!(
                    ":: Reconciled interrupted transaction metadata: {}",
                    report.reconciled.join(", ")
                );
            }
            if !report.unresolved.is_empty() {
                eprintln!(
                    "xpm: warning: interrupted transaction metadata could not be reconciled for: {}",
                    report.unresolved.join(", ")
                );
            }
        }
        Err(err) => {
            eprintln!("xpm: warning: failed to reconcile interrupted transactions: {err:#}");
        }
    }
}

pub(super) fn hooks_dir() -> PathBuf {
    std::env::var_os("XPM_HOOKS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/usr/lib/xpm/hooks"))
}

pub(super) fn run_phase_hooks(
    config: &XpmConfig,
    journal: &Journal,
    phase: &str,
    action: &str,
    abort: bool,
) -> Result<()> {
    let dir = hooks_dir().join(format!("{phase}-transaction.d"));
    let envs = vec![
        (
            "XPM_ROOT_DIR".to_string(),
            config.options.root_dir.display().to_string(),
        ),
        ("XPM_ACTION".to_string(), action.to_string()),
        (
            "XPM_JOURNAL".to_string(),
            journal.path.display().to_string(),
        ),
        (
            "XPM_PKG_NAMES".to_string(),
            journal
                .packages
                .iter()
                .map(|p| p.name.clone())
                .collect::<Vec<_>>()
                .join(" "),
        ),
        (
            "XPM_PKG_VERSIONS".to_string(),
            journal
                .packages
                .iter()
                .map(|p| p.to.clone().unwrap_or_default())
                .collect::<Vec<_>>()
                .join(" "),
        ),
    ];
    let outcome = run_transaction_hooks(&dir, &envs)
        .with_context(|| format!("failed to run {phase}-transaction hooks"))?;
    for hook in &outcome.ran {
        tracing::debug!(hook = %hook, "transaction hook ran");
    }
    if !outcome.failed.is_empty() {
        let list = outcome.failed.join(", ");
        if abort {
            anyhow::bail!("{phase}-transaction hook(s) failed: {list}");
        }
        eprintln!("xpm: warning: {phase}-transaction hook(s) failed: {list}");
    }
    Ok(())
}

/// Runs the pacman-style ALPM `.hook` files for one phase of a transaction.
///
/// This is what makes xpm transactions generation-aware: the distribution
/// ships `10-x-gen-pre.hook`/`20-x-gen-post.hook` in `/etc/pacman.d/hooks`.
pub(super) fn hook_paths_from_targets(
    targets: &[conflict::TargetManifest],
) -> Vec<(String, HookOperation)> {
    let mut paths = Vec::new();
    for target in targets {
        if target.old_files.is_empty() {
            for file in &target.files {
                paths.push((file.clone(), HookOperation::Install));
            }
            continue;
        }

        let old: std::collections::HashSet<&str> =
            target.old_files.iter().map(String::as_str).collect();
        let new: std::collections::HashSet<&str> =
            target.files.iter().map(String::as_str).collect();

        for file in &target.files {
            if !old.contains(file.as_str()) {
                paths.push((file.clone(), HookOperation::Upgrade));
            }
        }
        for file in &target.old_files {
            if !new.contains(file.as_str()) {
                paths.push((file.clone(), HookOperation::Upgrade));
            }
        }
    }
    paths.sort();
    paths.dedup();
    paths
}

pub(super) fn hook_paths_for_removals(
    local_db_dir: &Path,
    names: &[String],
) -> Result<Vec<(String, HookOperation)>> {
    let mut paths = Vec::new();
    for name in names {
        for file in local_db::read_files(local_db_dir, name)? {
            paths.push((file, HookOperation::Remove));
        }
    }
    paths.sort();
    paths.dedup();
    Ok(paths)
}

pub(super) fn run_alpm_hooks(
    config: &XpmConfig,
    packages: &[JournalPackage],
    paths: &[(String, HookOperation)],
    when: HookWhen,
    policy: Option<&KernelPolicy>,
) -> Result<()> {
    if !config.options.alpm_hooks {
        tracing::debug!("ALPM hooks disabled for this transaction");
        return Ok(());
    }

    let transaction = HookTransaction {
        packages: packages
            .iter()
            .map(|pkg| {
                let operation = match (&pkg.from, &pkg.to) {
                    (None, Some(_)) => HookOperation::Install,
                    (Some(_), None) => HookOperation::Remove,
                    _ => HookOperation::Upgrade,
                };
                (pkg.name.as_str(), operation)
            })
            .collect(),
        paths: paths.to_vec(),
    };

    let hooks = alpm_hooks::load_hooks(&alpm_hooks::hook_dirs_for(&config.options.root_dir))
        .context("failed to load ALPM hooks")?;
    if hooks.is_empty() {
        return Ok(());
    }

    let installed = alpm_hooks::installed_names(&config.options.db_path.join("local"));
    let failures = alpm_hooks::run_hooks(
        &hooks,
        when,
        &transaction,
        &config.options.root_dir,
        &config.options.db_path,
        policy,
        |name| installed.contains(name),
    )?;
    let warnings = alpm_hooks::enforce_failures(when, &failures)?;
    for warning in warnings {
        eprintln!("xpm: warning: ALPM hook failed: {warning}");
    }
    Ok(())
}

/// Prepares, commits and journals a transaction, running the hook
/// directories around it.
pub(super) fn commit_transaction(
    config: &XpmConfig,
    action: &str,
    packages: Vec<JournalPackage>,
    hook_paths: Vec<(String, HookOperation)>,
    force: bool,
    tx: &mut Transaction,
) -> Result<()> {
    let mut journal = Journal::start(
        &journal_dir(config),
        action,
        &config.options.root_dir,
        packages,
    )
    .context("failed to start the transaction journal")?;

    if force && tx.kernel_policy().is_some() {
        journal.forced = journal
            .packages
            .iter()
            .map(|pkg| JournalForce {
                package: pkg.name.clone(),
                operation: policy_operation(pkg).to_string(),
                reason: "policy --force".to_string(),
            })
            .collect();
        journal
            .persist()
            .context("failed to record --force in the transaction journal")?;
        println!(
            ":: policy: --force recorded in the journal for {} package(s)",
            journal.forced.len()
        );
        tracing::warn!(
            action,
            packages = journal.forced.len(),
            "policy --force used for this transaction"
        );
    }

    let result = (|| -> Result<()> {
        run_phase_hooks(config, &journal, "pre", action, true)?;
        run_alpm_hooks(
            config,
            &journal.packages,
            &hook_paths,
            HookWhen::PreTransaction,
            tx.kernel_policy(),
        )?;
        println!(
            ":: Preparing transaction ({} operation(s))...",
            tx.operation_count()
        );
        tx.prepare().context("transaction preparation failed")?;
        println!(":: Committing transaction...");
        tx.commit().context("transaction commit failed")?;

        // Built-in policy actions run immediately after the commit, before the
        // post hooks that snapshot generations. They never fail the
        // transaction: a missing optional tool is reported and recorded.
        if matches!(action, "install" | "upgrade" | "remove") {
            let actions = run_policy_actions(tx, &journal.packages);
            journal.actions = actions;
        }

        run_phase_hooks(config, &journal, "post", action, false)?;
        run_alpm_hooks(
            config,
            &journal.packages,
            &hook_paths,
            HookWhen::PostTransaction,
            tx.kernel_policy(),
        )?;
        Ok(())
    })();

    match &result {
        Ok(()) => {
            // Link the finished transaction to the generation that is current
            // after the post hooks (the generation engine ships one that
            // snapshots here). Absent/unreadable state leaves `None`.
            journal.generation = generations::read_current(&config.options.root_dir);
            journal
                .finish("ok", None)
                .context("failed to finalize the transaction journal")?;
        }
        Err(e) => {
            let _ = journal.finish("failed", Some(format!("{e:#}")));
        }
    }
    result
}

/// Transaction operation name used by policy actions and journals.
fn policy_operation(pkg: &JournalPackage) -> &'static str {
    match (&pkg.from, &pkg.to) {
        (None, Some(_)) => "install",
        (Some(_), None) => "remove",
        _ => "upgrade",
    }
}

/// Finds the `x` entrypoint: PATH first (tests and custom installs), then the
/// conventional `/usr/bin/x`.
fn find_x() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let candidate = dir.join("x");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let fallback = PathBuf::from("/usr/bin/x");
    fallback.is_file().then_some(fallback)
}

fn run_kernel_sync(root: &Path) -> String {
    let Some(x) = find_x() else {
        return "skipped: x not found in PATH or /usr/bin/x".to_string();
    };
    let mut command = Command::new(&x);
    command.args(["kernel", "sync"]);
    if root != Path::new("/") {
        command
            .env("X_KERNEL_KAVRION_DIR", root.join("usr/lib/kavrion/kernel"))
            .env("X_KERNEL_ESP_DIR", root.join("boot"))
            .env("X_KERNEL_SYNC_ALLOW_NONROOT", "1");
    }
    match command.status() {
        Ok(status) if status.success() => format!("ok ({} kernel sync)", x.display()),
        Ok(status) => format!("failed: {} kernel sync exited with {status}", x.display()),
        Err(error) => format!("failed: could not run {} kernel sync: {error}", x.display()),
    }
}

/// Runs the built-in actions declared by the policy for every package in the
/// transaction. Unknown/not-yet-implemented actions are reported, never
/// executed; action failures never roll back a committed transaction.
fn run_policy_actions(tx: &Transaction, packages: &[JournalPackage]) -> Vec<JournalAction> {
    let Some(policy) = tx.kernel_policy() else {
        return Vec::new();
    };
    let mut actions = Vec::new();

    for pkg in packages {
        let operation = policy_operation(pkg);
        let Some(action) = policy.action_for(&pkg.name, operation) else {
            continue;
        };

        let result = match action.action.as_str() {
            "kernel-sync" => run_kernel_sync(tx.root_dir()),
            "policy-reload" => match KernelPolicy::load_with_root(tx.root_dir()) {
                Ok(_) => "ok".to_string(),
                Err(error) => format!("failed: {error}"),
            },
            "module-index" => match xpm_core::kavrion_modules::write_index(tx.root_dir()) {
                Ok(index) => format!(
                    "ok: {} module(s), {} ({})",
                    index.entries,
                    index.path.display(),
                    if index.changed {
                        "updated"
                    } else {
                        "unchanged"
                    }
                ),
                Err(error) => format!("failed: {error}"),
            },
            "boot-sync" => format!(
                "skipped: {} is not implemented; no command executed",
                action.action
            ),
            other => format!("skipped: unknown action {other}"),
        };

        if result.starts_with("ok") {
            println!(
                ":: policy: action {} for {} ({operation}): {result}",
                action.action, pkg.name
            );
            tracing::info!(
                package = %pkg.name,
                action = %action.action,
                operation,
                result = %result,
                "kernel policy action executed"
            );
        } else {
            println!(
                ":: policy: warning: {} for {} ({operation}): {result}",
                action.action, pkg.name
            );
            tracing::warn!(
                package = %pkg.name,
                action = %action.action,
                operation,
                result = %result,
                "kernel policy action not completed"
            );
        }

        actions.push(JournalAction {
            package: pkg.name.clone(),
            action: action.action.clone(),
            operation: operation.to_string(),
            result,
        });
    }

    actions
}
