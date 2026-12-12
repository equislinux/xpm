//! Upgrade execution: download, verify, transact and record.

use super::super::download::{
    prefetch_downloads, read_metadata_parallel, verify_signatures_parallel,
};
use super::*;

pub(super) fn run(config: &XpmConfig, args: &cli::UpgradeArgs, plan: UpgradePlan) -> Result<()> {
    let local_db_dir = config.options.db_path.join("local");
    let cache_dir = &config.options.cache_dir;
    let arch = config
        .options
        .architecture
        .clone()
        .unwrap_or_else(|| std::env::consts::ARCH.to_string());
    let overwrite = conflict::OverwritePatterns::parse(&args.overwrite);
    let mut target_manifests: Vec<conflict::TargetManifest> = Vec::new();
    let mut target_pkgs: Vec<depcheck::InstallTarget> = Vec::new();

    let mut tx = open_transaction(config)?;
    // Re-read the local database once the transaction lock is held. The plan
    // used its own snapshot before the confirmation prompt; execute must see
    // the same state other package-manager writers would observe.
    let snapshot = InstalledSnapshot::load(&local_db_dir)?;
    let hooks = HookChain::default();
    tx.set_hooks(hooks);
    tx.set_shell_integration(
        config.options.shell_integration && config.options.root_dir != Path::new("/"),
    );
    tx.set_scriptlet_mode(config.options.scriptlet_mode);
    if let Some(policy) = active_kernel_policy(config)? {
        tx.set_kernel_policy(policy.policy);
    }
    tx.set_parallel_upgrade_extract(config.options.parallel_upgrade_extract);

    // Fetch and verify the whole upgrade plan before touching the transaction.
    // The shared pipeline comes from `install`: parallel downloads, checksum
    // validation, mirror failover and parallel signature verification.
    let resolved: Vec<(Repository, RepoEntry, bool)> = plan
        .items
        .iter()
        .map(|item| (item.repo.clone(), item.entry.clone(), item.is_new))
        .collect();
    let keyring_path = config.options.keyring_path();
    let mirrors = prefetch_downloads(
        &resolved,
        &HashMap::new(),
        false,
        &arch,
        cache_dir,
        config.options.parallel_downloads,
        true,
    )?;
    let verification = verify_signatures_parallel(
        &resolved,
        &mirrors,
        &HashMap::new(),
        false,
        &arch,
        cache_dir,
        &keyring_path,
        config.options.sig_level,
        config.options.parallel_downloads,
    )?;
    let mut metadata_by_index: Vec<Option<Arc<PackageMetadata>>> = vec![None; resolved.len()];
    let mut metadata_plan = Vec::new();
    let mut metadata_indices = Vec::new();
    for (index, item) in resolved.iter().enumerate() {
        let signature_failed = matches!(verification.get(index), Some(Some(Err(_))));
        if !signature_failed {
            metadata_plan.push(item.clone());
            metadata_indices.push(index);
        }
    }
    let parsed = read_metadata_parallel(
        &metadata_plan,
        &arch,
        cache_dir,
        config.options.parallel_downloads,
    )?;
    for (metadata, index) in parsed.into_iter().zip(metadata_indices) {
        metadata_by_index[index] = Some(metadata);
    }

    let mut journal_pkgs = Vec::new();

    for (index, item) in plan.items.into_iter().enumerate() {
        let repo = &item.repo;
        let entry = &item.entry;
        let local_version = &item.local_version;
        let is_new = item.is_new;
        let filename = entry.resolved_filename(&arch);
        let dest = cache_dir.join(&filename);

        let mut mirror = mirrors[index].clone().ok_or_else(|| {
            anyhow::anyhow!(
                "failed to download '{}' from repo '{}'",
                entry.name,
                repo.name
            )
        })?;
        let mut metadata = metadata_by_index[index].clone();

        // A cached package only reaches this point after its SHA-256 matched
        // the repository metadata. If its cached signature is stale/corrupt,
        // fetch a fresh package + signature once instead of failing the whole
        // upgrade on an old cache artifact.
        if let Some(Some(Err(err))) = verification.get(index) {
            tracing::warn!(
                package = %entry.name,
                error = %err,
                "signature verification failed; re-downloading package"
            );
            let urls = package_download_candidates(repo, &arch, entry);
            mirror = download_first_available_checked(&urls, &dest, 1, entry.sha256sum.as_deref())
                .with_context(|| {
                    format!(
                        "failed to re-download '{}' from repo '{}'",
                        entry.name, repo.name
                    )
                })?;

            let sig_level = repo.sig_level.unwrap_or(config.options.sig_level);
            let mut sig_urls: Vec<String> = package_download_candidates(repo, &arch, entry)
                .into_iter()
                .map(|url| format!("{url}.sig"))
                .collect();
            sig_urls.retain(|url| url != &format!("{mirror}.sig"));
            sig_urls.insert(0, format!("{mirror}.sig"));
            verify_remote_signature_any(
                &dest,
                &sig_urls,
                sig_level,
                &keyring_path,
                1,
                entry.sha256sum.as_deref(),
            )
            .with_context(|| {
                format!(
                    "signature verification failed for '{}' from repo '{}' after re-download",
                    entry.name, repo.name
                )
            })?;
            metadata = Some(Arc::new(read_metadata(&dest).with_context(|| {
                format!("failed to read metadata from {}", dest.display())
            })?));
        }
        let metadata =
            metadata.ok_or_else(|| anyhow::anyhow!("missing metadata for {}", dest.display()))?;

        tx.cache_package_metadata(dest.clone(), metadata.clone());
        target_manifests.push(target_manifest(&local_db_dir, &entry.name, &metadata)?);
        target_pkgs.push(install_target(&metadata.meta, &entry.version));

        let record_reason = if let Some((_, _, old_reason)) = &item.replaced {
            *old_reason
        } else if is_new {
            InstallReason::Dep
        } else {
            snapshot
                .reason(&entry.name)
                .unwrap_or(InstallReason::Explicit)
        };
        let origin = Some(repo.name.clone());

        // Replacements remove the old package first; the new package is a
        // fresh install that inherits the old reason.
        let mut journal_pkg = if let Some((old_name, old_version, _)) = &item.replaced {
            tx.add_remove(old_name.clone())
                .context("failed to add replacement removal to transaction")?;
            journal_pkgs.push(JournalPackage::remove(old_name, old_version));
            tx.add_install_with_record(
                entry.name.clone(),
                entry.version.clone(),
                dest.clone(),
                record_reason,
                origin.clone(),
            )
            .context("failed to add replacement install to transaction")?;
            JournalPackage::install(&entry.name, &entry.version)
        } else if is_new {
            tx.add_install_with_record(
                entry.name.clone(),
                entry.version.clone(),
                dest.clone(),
                record_reason,
                origin.clone(),
            )
            .context("failed to add install op to transaction")?;
            JournalPackage::install(&entry.name, &entry.version)
        } else {
            tx.add_upgrade_with_record(
                entry.name.clone(),
                local_version.clone(),
                entry.version.clone(),
                dest.clone(),
                record_reason,
                origin.clone(),
            )
            .context("failed to add upgrade op to transaction")?;
            JournalPackage::upgrade(&entry.name, local_version, &entry.version)
        };
        journal_pkg = journal_pkg.with_repo(&repo.name).with_source(&mirror);
        if let Some(sum) = entry.sha256sum.as_deref() {
            journal_pkg = journal_pkg.with_sha256(sum);
        }
        journal_pkgs.push(journal_pkg);
    }

    if args.download_only {
        println!(":: Download complete.");
        return Ok(());
    }

    let mut installed_pkgs = snapshot.packages();
    installed_pkgs.extend(assume_installed_pkgs(&plan.assumed));
    let added_pkgs: Vec<depcheck::InstalledPkg> = target_pkgs
        .iter()
        .map(|target| depcheck::InstalledPkg {
            name: target.name.clone(),
            version: target.version.clone(),
            depends: target.depends.clone(),
            provides: target.provides.clone(),
            reason: InstallReason::Explicit,
        })
        .collect();
    let transaction_paths: HashSet<String> = target_manifests
        .iter()
        .flat_map(|manifest| manifest.files.iter().cloned())
        .collect();
    tx.set_transaction_paths(Arc::new(transaction_paths));

    depcheck::check_installed_closure(&installed_pkgs, &plan.removed_upgrade_names, &added_pkgs)
        .context("upgrade reverse-dependency check failed")?;
    depcheck::check_install(&installed_pkgs, &target_pkgs)
        .context("upgrade dependency check failed")?;
    check_transaction_file_conflicts(
        config,
        &local_db_dir,
        &target_manifests,
        &plan.removed_upgrade_names,
        &overwrite,
    )?;

    commit_transaction(
        config,
        "upgrade",
        journal_pkgs,
        hook_paths_from_targets(&target_manifests),
        args.force,
        &mut tx,
    )?;

    println!(":: Upgrade complete.");
    Ok(())
}
