//! Local/sync database readers and transaction manifests shared by commands.

use super::*;

/// Build a resolver candidate from a sync database entry.
pub(super) fn resolver_candidate(repo: &str, entry: &RepoEntry) -> PackageCandidate {
    PackageCandidate {
        name: entry.name.clone(),
        version: Version::parse(&entry.version),
        repo: Some(repo.to_string()),
        depends: entry
            .depends
            .iter()
            .map(|d| DepConstraint::parse(d))
            .collect(),
        conflicts: entry
            .conflicts
            .iter()
            .map(|c| DepConstraint::parse(c))
            .collect(),
        provides: entry
            .provides
            .iter()
            .map(|p| DepConstraint::parse(p))
            .collect(),
        replaces: entry
            .replaces
            .iter()
            .map(|r| DepConstraint::parse(r))
            .collect(),
        optdepends: entry.opt_depends.clone(),
    }
}

pub(super) fn load_installed_pkgs(local_db_dir: &Path) -> Result<Vec<depcheck::InstalledPkg>> {
    InstalledSnapshot::load(local_db_dir).map(|snapshot| snapshot.packages())
}

/// One-pass view of the local database metadata needed by transaction
/// planning. Upgrades previously re-read versions, groups, reasons,
/// dependencies and provides several times per command.
pub(super) struct InstalledSnapshot {
    versions: HashMap<String, String>,
    depends: HashMap<String, Vec<String>>,
    provides: HashMap<String, Vec<String>>,
    groups: HashMap<String, Vec<String>>,
    reasons: HashMap<String, InstallReason>,
}

struct SnapshotEntry {
    name: String,
    version: String,
    depends: Vec<String>,
    provides: Vec<String>,
    groups: Vec<String>,
    reason: InstallReason,
}

type SnapshotResults = Mutex<Vec<Option<Result<Option<SnapshotEntry>, String>>>>;

fn read_snapshot_entry(
    local_db_dir: &Path,
    name: &str,
    include_groups: bool,
) -> Result<Option<SnapshotEntry>, String> {
    let version_path = local_db_dir.join(name).join("version");
    let version = match std::fs::read_to_string(&version_path) {
        Ok(raw) => raw.trim().to_string(),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => {
            return Err(format!("failed to read {}: {err}", version_path.display()));
        }
    };
    if version.is_empty() {
        return Ok(None);
    }

    let depends = local_db::read_depends(local_db_dir, name)
        .map_err(|err| format!("failed to read depends for {name}: {err:#}"))?
        .unwrap_or_default();
    let provides = local_db::read_provides(local_db_dir, name)
        .map_err(|err| format!("failed to read provides for {name}: {err:#}"))?;
    let groups = if include_groups {
        local_db::read_groups(local_db_dir, name)
            .map_err(|err| format!("failed to read groups for {name}: {err:#}"))?
    } else {
        Vec::new()
    };
    let reason = InstallReason::read(local_db_dir, name);

    Ok(Some(SnapshotEntry {
        name: name.to_string(),
        version,
        depends,
        provides,
        groups,
        reason,
    }))
}

impl InstalledSnapshot {
    pub(super) fn load(local_db_dir: &Path) -> Result<Self> {
        Self::load_internal(local_db_dir, false)
    }

    /// Loads the extra group metadata needed by replacement/upgrade planning.
    pub(super) fn load_for_upgrade(local_db_dir: &Path) -> Result<Self> {
        Self::load_internal(local_db_dir, true)
    }

    fn load_internal(local_db_dir: &Path, include_groups: bool) -> Result<Self> {
        let mut snapshot = Self {
            versions: HashMap::new(),
            depends: HashMap::new(),
            provides: HashMap::new(),
            groups: HashMap::new(),
            reasons: HashMap::new(),
        };

        if !local_db_dir.exists() {
            return Ok(snapshot);
        }

        let mut packages = Vec::new();
        for entry in std::fs::read_dir(local_db_dir)
            .with_context(|| format!("failed to read {}", local_db_dir.display()))?
        {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            packages.push(entry.file_name().to_string_lossy().into_owned());
        }

        if packages.is_empty() {
            return Ok(snapshot);
        }

        let workers = std::thread::available_parallelism()
            .map(|value| value.get())
            .unwrap_or(4)
            .min(8)
            .min(packages.len());
        let results: SnapshotResults = Mutex::new((0..packages.len()).map(|_| None).collect());
        let next = AtomicUsize::new(0);

        thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(name) = packages.get(index) else {
                        break;
                    };
                    let result = read_snapshot_entry(local_db_dir, name, include_groups);
                    if let Ok(mut slots) = results.lock() {
                        slots[index] = Some(result);
                    }
                });
            }
        });

        let results = results
            .into_inner()
            .unwrap_or_else(|poison| poison.into_inner());
        for result in results {
            match result {
                Some(Ok(Some(entry))) => {
                    snapshot.versions.insert(entry.name.clone(), entry.version);
                    snapshot.depends.insert(entry.name.clone(), entry.depends);
                    snapshot.provides.insert(entry.name.clone(), entry.provides);
                    if include_groups {
                        snapshot.groups.insert(entry.name.clone(), entry.groups);
                    }
                    snapshot.reasons.insert(entry.name, entry.reason);
                }
                Some(Ok(None)) => {}
                Some(Err(err)) => anyhow::bail!(err),
                None => anyhow::bail!("snapshot worker did not report a result"),
            }
        }

        Ok(snapshot)
    }

    pub(super) fn versions(&self) -> &HashMap<String, String> {
        &self.versions
    }

    pub(super) fn groups(&self, name: &str) -> &[String] {
        self.groups.get(name).map(Vec::as_slice).unwrap_or(&[])
    }

    pub(super) fn reason(&self, name: &str) -> Option<InstallReason> {
        self.reasons.get(name).copied()
    }

    pub(super) fn packages(&self) -> Vec<depcheck::InstalledPkg> {
        let mut packages = Vec::with_capacity(self.versions.len());
        for (name, version) in &self.versions {
            packages.push(depcheck::InstalledPkg {
                name: name.clone(),
                version: Version::parse(version),
                depends: self
                    .depends
                    .get(name)
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .map(|dep| DepConstraint::parse(&dep))
                    .collect(),
                provides: self
                    .provides
                    .get(name)
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .map(|provide| DepConstraint::parse(&provide))
                    .collect(),
                reason: self
                    .reasons
                    .get(name)
                    .copied()
                    .unwrap_or(InstallReason::Explicit),
            });
        }
        packages
    }
}

pub(super) fn assume_installed_pkgs(
    candidates: &[PackageCandidate],
) -> Vec<depcheck::InstalledPkg> {
    candidates
        .iter()
        .map(|candidate| depcheck::InstalledPkg {
            name: candidate.name.clone(),
            version: candidate.version.clone(),
            depends: Vec::new(),
            provides: Vec::new(),
            reason: InstallReason::Explicit,
        })
        .collect()
}

pub(super) fn load_installed_candidates(local_db_dir: &Path) -> Result<Vec<PackageCandidate>> {
    let installed = read_installed_versions(local_db_dir)?;
    let mut candidates = Vec::with_capacity(installed.len());

    for (name, version) in installed {
        let provides = local_db::read_provides(local_db_dir, &name)?
            .into_iter()
            .map(|provide| DepConstraint::parse(&provide))
            .collect();
        candidates.push(PackageCandidate {
            name,
            version: Version::parse(&version),
            repo: None,
            depends: Vec::new(),
            conflicts: Vec::new(),
            provides,
            replaces: Vec::new(),
            optdepends: Vec::new(),
        });
    }

    Ok(candidates)
}

pub(super) fn read_installed_versions(local_db_dir: &Path) -> Result<HashMap<String, String>> {
    let mut installed = HashMap::new();

    if !local_db_dir.exists() {
        return Ok(installed);
    }

    for entry in std::fs::read_dir(local_db_dir)
        .with_context(|| format!("failed to read {}", local_db_dir.display()))?
    {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if !file_type.is_dir() {
            continue;
        }

        let pkg_name = entry.file_name().to_string_lossy().into_owned();
        let version_path = entry.path().join("version");
        if !version_path.exists() {
            continue;
        }

        let version = std::fs::read_to_string(&version_path)
            .with_context(|| format!("failed to read {}", version_path.display()))?
            .trim()
            .to_string();

        if !version.is_empty() {
            installed.insert(pkg_name, version);
        }
    }

    Ok(installed)
}

pub(super) fn read_latest_remote_entries(
    config: &XpmConfig,
    sync_dir: &Path,
) -> Result<HashMap<String, (Repository, xpm_core::repo_db::RepoEntry)>> {
    let mut latest = HashMap::new();

    for repo in &config.repositories {
        let db_path = sync_dir.join(format!("{}.db", repo.name));
        if !db_path.exists() {
            continue;
        }

        let db = parse_sync_db_cached(&db_path, &repo.name)
            .with_context(|| format!("failed to parse sync db {}", db_path.display()))?;

        // Preserve repository priority order: first repo that contains a package wins.
        let mut best_by_name: HashMap<String, xpm_core::repo_db::RepoEntry> = HashMap::new();
        for entry in db.entries {
            match best_by_name.get(&entry.name) {
                Some(existing) => {
                    if Version::cmp_versions(&entry.version, &existing.version).is_gt() {
                        best_by_name.insert(entry.name.clone(), entry);
                    }
                }
                None => {
                    best_by_name.insert(entry.name.clone(), entry);
                }
            }
        }

        for (name, entry) in best_by_name {
            latest.entry(name).or_insert_with(|| (repo.clone(), entry));
        }
    }

    Ok(latest)
}

pub(super) fn install_target(meta: &PackageMeta, version: &str) -> depcheck::InstallTarget {
    depcheck::InstallTarget {
        name: meta.name.clone(),
        version: Version::parse(version),
        depends: meta
            .depends
            .iter()
            .map(|dep| DepConstraint::parse(dep))
            .collect(),
        provides: meta
            .provides
            .iter()
            .map(|provide| DepConstraint::parse(provide))
            .collect(),
        conflicts: meta
            .conflicts
            .iter()
            .map(|conflict| DepConstraint::parse(conflict))
            .collect(),
    }
}

pub(super) fn target_manifest(
    local_db_dir: &Path,
    name: &str,
    metadata: &PackageMetadata,
) -> Result<conflict::TargetManifest> {
    let old_files = if local_db_dir.join(name).is_dir() {
        local_db::read_files(local_db_dir, name)?
    } else {
        Vec::new()
    };
    Ok(conflict::TargetManifest {
        name: name.to_string(),
        files: metadata.files.clone(),
        backups: metadata.meta.backup.clone(),
        old_files,
    })
}

pub(super) fn load_installed_manifests(
    local_db_dir: &Path,
) -> Result<Vec<conflict::InstalledManifest>> {
    let mut manifests = Vec::new();
    if !local_db_dir.exists() {
        return Ok(manifests);
    }

    for entry in std::fs::read_dir(local_db_dir)
        .with_context(|| format!("failed to read {}", local_db_dir.display()))?
    {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        manifests.push(conflict::InstalledManifest {
            files: local_db::read_files(local_db_dir, &name)?,
            backups: local_db::read_backup_list(local_db_dir, &name)?,
            name,
        });
    }
    Ok(manifests)
}

pub(super) fn check_transaction_file_conflicts(
    config: &XpmConfig,
    local_db_dir: &Path,
    targets: &[conflict::TargetManifest],
    removed: &[String],
    overwrite: &conflict::OverwritePatterns,
) -> Result<()> {
    if targets.is_empty() {
        return Ok(());
    }
    let removed: std::collections::HashSet<String> = removed.iter().cloned().collect();
    let installed = load_installed_manifests(local_db_dir)?;
    let conflicts = conflict::check_file_conflicts_with_removals(
        &config.options.root_dir,
        &installed,
        targets,
        &removed,
        overwrite,
    )
    .context("failed to check file conflicts")?;

    if conflicts.is_empty() {
        return Ok(());
    }

    eprintln!("error: failed to commit transaction (conflicting files)");
    for file_conflict in &conflicts {
        match file_conflict.kind {
            conflict::ConflictKind::TargetTarget => {
                eprintln!(
                    "{}: {} exists in both '{}' and '{}'",
                    file_conflict.target,
                    file_conflict.path,
                    file_conflict.target,
                    file_conflict.other_target.as_deref().unwrap_or("?")
                );
            }
            conflict::ConflictKind::FilesystemOwned => {
                eprintln!(
                    "{}: {} exists in filesystem (owned by {})",
                    file_conflict.target,
                    file_conflict.path,
                    file_conflict.owner.as_deref().unwrap_or("?")
                );
            }
            conflict::ConflictKind::FilesystemUnowned => {
                eprintln!(
                    "{}: {} exists in filesystem",
                    file_conflict.target, file_conflict.path
                );
            }
        }
    }
    anyhow::bail!("failed to commit transaction (conflicting files)");
}
