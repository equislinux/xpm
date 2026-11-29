//! Parallel package download prefetch and signature verification.

use super::*;

struct DownloadJob {
    index: usize,
    urls: Vec<String>,
    dest: PathBuf,
    sha256: Option<String>,
}

type MetadataResults = Mutex<Vec<Option<Result<Arc<PackageMetadata>, String>>>>;

/// Download all resolved packages before the sequential verification and
/// transaction phases. Network I/O is parallel; signatures, hashes, metadata
/// and transaction ordering stay sequential.
///
/// When `strict_cache` is set, a cached file without a repository checksum is
/// never reused: the package is downloaded again. Callers that need a cache
/// hit to be backed by integrity metadata (upgrades) enable it; the install
/// path keeps its historical behavior.
pub(super) fn prefetch_downloads(
    resolved: &[(Repository, RepoEntry, bool)],
    installed: &HashMap<String, String>,
    needed: bool,
    arch: &str,
    cache_dir: &Path,
    parallel_downloads: u32,
    strict_cache: bool,
) -> Result<Vec<Option<String>>> {
    // Downloads and cache validation are prepared first, then both run in
    // parallel. Cached packages with a repository checksum are verified by a
    // worker pool instead of hashing the whole cache on the main thread.
    let mut pending: Vec<Option<DownloadJob>> = (0..resolved.len()).map(|_| None).collect();
    let mut cache_checks: Vec<(usize, PathBuf, String)> = Vec::new();
    let mut mirrors = vec![None; resolved.len()];

    for (index, (repo, entry, _)) in resolved.iter().enumerate() {
        if needed
            && installed
                .get(&entry.name)
                .is_some_and(|current| Version::parse(current) == Version::parse(&entry.version))
        {
            continue;
        }
        let dest = cache_dir.join(entry.resolved_filename(arch));
        let urls = package_download_candidates(repo, arch, entry);
        let checksum = entry
            .sha256sum
            .as_deref()
            .filter(|sum| !sum.trim().is_empty());
        if dest.is_file() {
            match checksum {
                Some(sum) => {
                    // Defer the checksum to the parallel verification phase.
                    pending[index] = Some(DownloadJob {
                        index,
                        urls,
                        dest: dest.clone(),
                        sha256: Some(sum.to_string()),
                    });
                    cache_checks.push((index, dest, sum.to_string()));
                    continue;
                }
                None => {
                    if !strict_cache && fs::metadata(&dest).is_ok_and(|meta| meta.len() > 0) {
                        // pacman reuses its package cache; xpm should not
                        // re-download every package on every phase.
                        mirrors[index] = urls.first().cloned();
                        continue;
                    }
                }
            }
        }
        pending[index] = Some(DownloadJob {
            index,
            urls,
            dest,
            sha256: checksum.map(|sum| sum.to_string()),
        });
    }

    if !cache_checks.is_empty() {
        let cpu_workers = std::thread::available_parallelism()
            .map(|value| value.get())
            .unwrap_or(4)
            .min(8);
        let workers = (parallel_downloads.max(1) as usize)
            .min(cache_checks.len())
            .min(cpu_workers);
        let valid: Mutex<Vec<Option<bool>>> =
            Mutex::new((0..cache_checks.len()).map(|_| None).collect());
        let next = AtomicUsize::new(0);

        thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| loop {
                    let check_index = next.fetch_add(1, Ordering::Relaxed);
                    let Some((_, dest, sum)) = cache_checks.get(check_index) else {
                        break;
                    };
                    let valid_entry = verify_sha256(dest, sum).is_ok();
                    if let Ok(mut slots) = valid.lock() {
                        slots[check_index] = Some(valid_entry);
                    }
                });
            }
        });

        let valid = valid
            .into_inner()
            .unwrap_or_else(|poison| poison.into_inner());
        for (check_index, (target_index, _, _)) in cache_checks.iter().enumerate() {
            if valid[check_index] == Some(true) {
                if let Some(job) = pending[*target_index].take() {
                    mirrors[*target_index] = job.urls.first().cloned();
                }
            }
        }
    }

    let mut jobs = Vec::new();
    for mut job in pending.into_iter().flatten() {
        let Some((repo, _, _)) = resolved.get(job.index) else {
            continue;
        };
        let server_count = repo.server.len();
        if server_count > 1 && job.urls.len() >= server_count {
            // Spread concurrent workers across the configured mirrors, but
            // keep derived fallback URLs (native .xp) at the end so they can
            // never be tried before a real repository server.
            job.urls[..server_count].rotate_left(job.index % server_count);
        }
        jobs.push(job);
    }

    if jobs.is_empty() {
        return Ok(mirrors);
    }

    let workers = (parallel_downloads.max(1) as usize).min(jobs.len());
    if workers == 1 {
        for job in jobs {
            let mirror =
                download_first_available_checked(&job.urls, &job.dest, 3, job.sha256.as_deref())
                    .with_context(|| {
                        format!(
                            "failed to download '{}' from any mirror",
                            job.dest.display()
                        )
                    })?;
            mirrors[job.index] = Some(mirror);
        }
        return Ok(mirrors);
    }

    let results: Mutex<Vec<Option<Result<String, String>>>> =
        Mutex::new((0..jobs.len()).map(|_| None).collect());
    let next = AtomicUsize::new(0);
    let progress = ParallelDownloadProgress::new(jobs.len());
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(job) = jobs.get(index) else {
                    break;
                };
                let result = download_first_available_tracked(
                    &job.urls,
                    &job.dest,
                    3,
                    &progress,
                    job.sha256.as_deref(),
                )
                .map_err(|err| err.to_string());
                progress.complete_job();
                if let Ok(mut slots) = results.lock() {
                    slots[index] = Some(result);
                }
            });
        }
    });

    let results = results
        .into_inner()
        .unwrap_or_else(|poison| poison.into_inner());
    for (index, result) in results.into_iter().enumerate() {
        match result {
            Some(Ok(mirror)) => mirrors[jobs[index].index] = Some(mirror),
            Some(Err(err)) => {
                anyhow::bail!("failed to download '{}': {err}", jobs[index].dest.display())
            }
            None => anyhow::bail!("download worker did not report a result"),
        }
    }
    Ok(mirrors)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn verify_signatures_parallel(
    resolved: &[(Repository, RepoEntry, bool)],
    mirrors: &[Option<String>],
    installed: &HashMap<String, String>,
    needed: bool,
    arch: &str,
    cache_dir: &Path,
    keyring_path: &Path,
    default_sig_level: SigLevel,
    parallel: u32,
) -> Result<Vec<Option<Result<(), String>>>> {
    struct Job {
        index: usize,
        name: String,
        repo: String,
        dest: PathBuf,
        sig_urls: Vec<String>,
        sig_level: SigLevel,
        sha256: Option<String>,
    }

    let mut jobs = Vec::new();
    for (index, (repo, entry, _)) in resolved.iter().enumerate() {
        if needed
            && installed
                .get(&entry.name)
                .is_some_and(|current| Version::parse(current) == Version::parse(&entry.version))
        {
            continue;
        }
        let Some(mirror) = mirrors[index].clone() else {
            continue;
        };
        let dest = cache_dir.join(entry.resolved_filename(arch));
        let sig_level = repo.sig_level.unwrap_or(default_sig_level);
        let mut sig_urls: Vec<String> = package_download_candidates(repo, arch, entry)
            .into_iter()
            .map(|url| format!("{url}.sig"))
            .collect();
        sig_urls.retain(|url| url != &format!("{mirror}.sig"));
        sig_urls.insert(0, format!("{mirror}.sig"));
        jobs.push(Job {
            index,
            name: entry.name.clone(),
            repo: repo.name.clone(),
            dest,
            sig_urls,
            sig_level,
            sha256: entry
                .sha256sum
                .as_deref()
                .filter(|sum| !sum.trim().is_empty())
                .map(str::to_string),
        });
    }

    let results: Mutex<Vec<Option<Result<(), String>>>> =
        Mutex::new((0..resolved.len()).map(|_| None).collect());
    if jobs.is_empty() {
        return Ok(results
            .into_inner()
            .unwrap_or_else(|poison| poison.into_inner()));
    }

    let workers = (parallel.max(1) as usize).min(jobs.len());
    let verify_progress = Arc::new(OperationProgress::new(
        "Verifying signatures",
        jobs.len(),
        BarFill::Slash,
    ));
    let next = AtomicUsize::new(0);
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let job_index = next.fetch_add(1, Ordering::Relaxed);
                let Some(job) = jobs.get(job_index) else {
                    break;
                };
                let result = verify_remote_signature_any(
                    &job.dest,
                    &job.sig_urls,
                    job.sig_level,
                    keyring_path,
                    1,
                    job.sha256.as_deref(),
                )
                .map_err(|err| err.to_string());
                verify_progress.advance();
                if let Ok(mut slots) = results.lock() {
                    slots[job.index] = Some(result.map_err(|err| {
                        format!(
                            "signature verification failed for '{}' from repo '{}': {err}",
                            job.name, job.repo
                        )
                    }));
                }
            });
        }
    });
    verify_progress.finish();

    Ok(results
        .into_inner()
        .unwrap_or_else(|poison| poison.into_inner()))
}

/// Parse package metadata for every prepared download in parallel.
///
/// Metadata parsing decompresses one package per call and is independent for
/// each item, so upgrades can overlap it instead of serializing a full
/// transaction behind the slowest archive. Results keep the caller's order.
pub(super) fn read_metadata_parallel(
    resolved: &[(Repository, RepoEntry, bool)],
    arch: &str,
    cache_dir: &Path,
    workers: u32,
) -> Result<Vec<Arc<PackageMetadata>>> {
    if resolved.is_empty() {
        return Ok(Vec::new());
    }

    let cpu_workers = std::thread::available_parallelism()
        .map(|value| value.get())
        .unwrap_or(4)
        .min(8);
    let workers = (workers.max(1) as usize)
        .min(cpu_workers)
        .min(resolved.len());
    let results: MetadataResults = Mutex::new((0..resolved.len()).map(|_| None).collect());
    let next = AtomicUsize::new(0);

    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some((_, entry, _)) = resolved.get(index) else {
                    break;
                };
                let dest = cache_dir.join(entry.resolved_filename(arch));
                let result = read_metadata(&dest).map(Arc::new).map_err(|err| {
                    format!("failed to read metadata from {}: {err}", dest.display())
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
    let mut metadata = Vec::with_capacity(results.len());
    for result in results {
        match result {
            Some(Ok(artifact)) => metadata.push(artifact),
            Some(Err(err)) => anyhow::bail!(err),
            None => anyhow::bail!("metadata worker did not report a result"),
        }
    }
    Ok(metadata)
}
