//! Repository database synchronization.

use super::*;

pub(super) fn cmd_sync(config: &XpmConfig, args: &cli::SyncArgs) -> Result<()> {
    cmd_sync_with_options(config, args, true)
}

pub(super) fn cmd_sync_with_options(
    config: &XpmConfig,
    args: &cli::SyncArgs,
    need_files: bool,
) -> Result<()> {
    let force = if args.force { " (forced)" } else { "" };
    println!(":: Synchronizing package databases{force}...");

    let _lock = FileLock::acquire(&config.options.db_path.join("transaction.lock"))?;
    let mut failures: Vec<(String, String)> = Vec::new();

    let arch = config
        .options
        .architecture
        .clone()
        .unwrap_or_else(|| std::env::consts::ARCH.to_string());
    let sync_dir = config.options.db_path.join("sync");
    let sync_options = SyncOptions {
        force: args.force,
        need_files,
    };

    let remote_results = sync_repositories_in_parallel(
        &config.repositories,
        &arch,
        &sync_dir,
        3,
        config.options.parallel_downloads.max(1) as usize,
        config
            .options
            .database_sig_level
            .unwrap_or(config.options.sig_level),
        config.options.keyring_path(),
        sync_options,
    );
    let mut remote_by_repo: HashMap<String, Result<xpm_core::repo_sync::RepoSyncResult, XpmError>> =
        remote_results.into_iter().collect();

    for repo in &config.repositories {
        println!("   {} — {} server(s)", repo.name, repo.server.len());

        match remote_by_repo
            .remove(&repo.name)
            .unwrap_or_else(|| Err(XpmError::Other("missing remote sync result".to_string())))
        {
            Ok(result) => {
                println!("     mirror: {}", result.mirror);
                if result.db_downloaded {
                    println!("     remote: {}.db updated", repo.name);
                } else {
                    println!("     remote: {}.db up to date", repo.name);
                }
                if result.files_downloaded {
                    println!("     remote: {}.files updated", repo.name);
                }
            }
            Err(err) => {
                tracing::warn!(repo = %repo.name, error = %err, "remote sync failed");
                println!("     remote: unavailable ({err})");
                failures.push((repo.name.clone(), format!("{err}")));
            }
        }

        let db_path = sync_dir.join(format!("{}.db", repo.name));
        if db_path.exists() {
            match parse_sync_db_cached(&db_path, &repo.name) {
                Ok(mut db) => {
                    if need_files {
                        let files_path = sync_dir.join(format!("{}.files", repo.name));
                        if files_path.exists() {
                            if let Err(err) = merge_files_db(&files_path, &mut db) {
                                tracing::warn!(
                                    repo = %repo.name,
                                    path = %files_path.display(),
                                    error = %err,
                                    "failed to parse .files database"
                                );
                            }
                        }
                    }

                    if need_files {
                        let with_files = db.entries.iter().filter(|e| !e.files.is_empty()).count();
                        println!(
                            "     local db: {} package(s) loaded ({} with file lists)",
                            db.entries.len(),
                            with_files
                        );
                    } else {
                        println!("     local db: {} package(s) loaded", db.entries.len());
                    }
                }
                Err(err) => {
                    tracing::warn!(
                        repo = %repo.name,
                        path = %db_path.display(),
                        error = %err,
                        "failed to parse local sync database"
                    );
                    println!("     local db: parse error ({err})");
                    failures.push((repo.name.clone(), format!("invalid local database: {err}")));
                }
            }
        } else {
            println!(
                "     local db: not found at {}",
                display_rel_or_abs(&db_path)
            );
        }
    }
    if !failures.is_empty() {
        let summary = failures
            .iter()
            .map(|(repo, error)| format!("{repo}: {error}"))
            .collect::<Vec<_>>()
            .join("; ");
        anyhow::bail!("failed to synchronize all databases ({summary})");
    }

    println!(":: Sync complete.");
    Ok(())
}

type SyncEntriesResults = Mutex<Vec<Option<Result<Vec<RepoEntry>, String>>>>;

pub(super) fn read_all_sync_entries(
    config: &XpmConfig,
    sync_dir: &Path,
) -> Result<Vec<(Repository, RepoEntry)>> {
    let repos: Vec<&Repository> = config
        .repositories
        .iter()
        .filter(|repo| sync_dir.join(format!("{}.db", repo.name)).exists())
        .collect();
    if repos.is_empty() {
        return Ok(Vec::new());
    }

    let workers = std::thread::available_parallelism()
        .map(|value| value.get())
        .unwrap_or(4)
        .min(8)
        .min(repos.len());
    let results: SyncEntriesResults = Mutex::new((0..repos.len()).map(|_| None).collect());
    let next = AtomicUsize::new(0);

    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(&repo) = repos.get(index) else {
                    break;
                };
                let db_path = sync_dir.join(format!("{}.db", repo.name));
                let result = parse_sync_db_cached(&db_path, &repo.name)
                    .map(|db| db.entries)
                    .map_err(|err| {
                        format!(
                            "failed to parse sync db {}: {err:#}",
                            display_rel_or_abs(&db_path)
                        )
                    });
                if let Ok(mut slots) = results.lock() {
                    slots[index] = Some(result);
                }
            });
        }
    });

    let results = results
        .into_inner()
        .unwrap_or_else(|poison| poison.into_inner());
    let mut entries = Vec::new();
    for (index, result) in results.into_iter().enumerate() {
        let repo = repos[index];
        match result {
            Some(Ok(db_entries)) => {
                entries.extend(db_entries.into_iter().map(|entry| (repo.clone(), entry)));
            }
            Some(Err(err)) => anyhow::bail!(err),
            None => anyhow::bail!("sync db worker did not report a result"),
        }
    }
    Ok(entries)
}

pub(super) fn sync_repositories_in_parallel(
    repositories: &[Repository],
    arch: &str,
    sync_dir: &Path,
    retries: u32,
    max_parallel: usize,
    default_database_sig_level: xpm_core::config::SigLevel,
    keyring_path: PathBuf,
    options: SyncOptions,
) -> Vec<(
    String,
    Result<xpm_core::repo_sync::RepoSyncResult, XpmError>,
)> {
    let mut results = Vec::with_capacity(repositories.len());

    for chunk in repositories.chunks(max_parallel.max(1)) {
        let mut handles = Vec::with_capacity(chunk.len());

        for repo in chunk {
            let repo_clone = repo.clone();
            let arch_owned = arch.to_string();
            let sync_dir_owned = sync_dir.to_path_buf();
            let keyring_path_owned = keyring_path.clone();

            handles.push(thread::spawn(move || {
                let name = repo_clone.name.clone();
                let result = sync_repo_databases_with_options(
                    &repo_clone,
                    &arch_owned,
                    &sync_dir_owned,
                    retries,
                    default_database_sig_level,
                    &keyring_path_owned,
                    options,
                );
                (name, result)
            }));
        }

        for handle in handles {
            match handle.join() {
                Ok(result) => results.push(result),
                Err(_) => results.push((
                    "unknown".to_string(),
                    Err(XpmError::Other("sync worker thread panicked".to_string())),
                )),
            }
        }
    }

    results
}

pub(super) fn sync_repositories<'a>(
    config: &'a XpmConfig,
    requested: Option<&str>,
) -> Result<Vec<&'a Repository>> {
    if let Some(name) = requested {
        let selected: Vec<&Repository> = config
            .repositories
            .iter()
            .filter(|repo| repo.name == name)
            .collect();
        if selected.is_empty() {
            anyhow::bail!("repository '{name}' was not found");
        }
        Ok(selected)
    } else {
        Ok(config.repositories.iter().collect())
    }
}
