//! Repository database synchronization.

use std::thread;

use super::*;

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct MetadataState {
    etag: Option<String>,
    last_modified: Option<String>,
    #[serde(default)]
    mirror: Option<String>,
    #[serde(default)]
    sha256: Option<String>,
}

struct CachedMetadata {
    condition: DownloadCondition,
    sha256: String,
}

fn metadata_path(sync_dir: &Path, repo: &str, suffix: &str) -> PathBuf {
    sync_dir.join(format!(".{}.{}.meta.json", repo, suffix))
}

fn dirty_path(sync_dir: &Path, repo: &str) -> PathBuf {
    sync_dir.join(format!(".{}.files.dirty", repo))
}

/// Whether the file database for `repo` is known to be older than its `.db`.
pub fn files_database_dirty(sync_dir: &Path, repo: &str) -> bool {
    dirty_path(sync_dir, repo).is_file()
}

fn mark_files_dirty(sync_dir: &Path, repo: &str) {
    let _ = fs::write(dirty_path(sync_dir, repo), b"");
}

fn clear_files_dirty(sync_dir: &Path, repo: &str) {
    let _ = fs::remove_file(dirty_path(sync_dir, repo));
}

fn read_cached_metadata(metadata_path: &Path, dest: &Path, mirror: &str) -> Option<CachedMetadata> {
    if !dest.is_file() {
        return None;
    }
    let text = fs::read_to_string(metadata_path).ok()?;
    let state: MetadataState = serde_json::from_str(&text).ok()?;

    // A validator is only meaningful for the mirror that produced it. With a
    // different mirror, force a full download instead of trusting a possible
    // 304 for content we never verified from that server.
    if state.mirror.as_deref() != Some(mirror) {
        return None;
    }

    // Old metadata files did not store a checksum; they cannot be trusted for
    // a 304. Download once to rebuild the metadata with integrity data.
    let sha256 = state.sha256?;
    if state.etag.is_none() && state.last_modified.is_none() {
        return None;
    }

    Some(CachedMetadata {
        condition: DownloadCondition {
            etag: state.etag,
            last_modified: state.last_modified,
        },
        sha256,
    })
}

fn write_metadata(metadata_path: &Path, outcome: &DownloadOutcome, mirror: &str, sha256: &str) {
    let state = MetadataState {
        etag: outcome.etag.clone(),
        last_modified: outcome.last_modified.clone(),
        mirror: Some(mirror.to_string()),
        sha256: Some(sha256.to_string()),
    };
    if let Ok(text) = serde_json::to_string(&state) {
        let tmp = metadata_path.with_extension("tmp");
        if fs::write(&tmp, text).is_ok() {
            let _ = fs::rename(&tmp, metadata_path);
        }
    }
}

struct PreparedMetadata {
    downloaded: bool,
    outcome: DownloadOutcome,
    digest: Option<String>,
}

fn join_prepared(
    result: thread::Result<XpmResult<PreparedMetadata>>,
) -> XpmResult<PreparedMetadata> {
    match result {
        Ok(result) => result,
        Err(_) => Err(XpmError::Other("sync worker thread panicked".to_string())),
    }
}

fn publish_prepared(
    prepared: &PreparedMetadata,
    temp: &Path,
    dest: &Path,
    meta: &Path,
    mirror: &str,
) -> XpmResult<()> {
    if let Some(digest) = &prepared.digest {
        fs::rename(temp, dest)?;
        write_metadata(meta, &prepared.outcome, mirror, digest);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn download_metadata(
    url: &str,
    sig_url: &str,
    temp: &Path,
    dest: &Path,
    meta: &Path,
    mirror: &str,
    retries: u32,
    sig_level: SigLevel,
    keyring_path: &Path,
    force: bool,
    show_progress: bool,
) -> XpmResult<PreparedMetadata> {
    let cached = if force {
        None
    } else {
        read_cached_metadata(meta, dest, mirror)
    };
    let condition = cached.as_ref().map(|cached| &cached.condition);

    let mut outcome = match download_with_retries_outcome(
        url,
        temp,
        retries,
        show_progress,
        None,
        None,
        Some(METADATA_TIMEOUT),
        true,
        condition,
    ) {
        Ok(outcome) => outcome,
        Err(err) => {
            let _ = fs::remove_file(temp);
            return Err(err);
        }
    };

    if !outcome.downloaded {
        let local_valid = cached.as_ref().is_some_and(|cached| {
            sha256_hex_file(dest)
                .map(|actual| actual.eq_ignore_ascii_case(&cached.sha256))
                .unwrap_or(false)
        });
        if local_valid {
            return Ok(PreparedMetadata {
                downloaded: false,
                outcome,
                digest: None,
            });
        }

        tracing::warn!(
            url,
            "mirror reported metadata as unchanged but the local file failed integrity validation; downloading again"
        );
        outcome = match download_with_retries_outcome(
            url,
            temp,
            retries,
            show_progress,
            None,
            None,
            Some(METADATA_TIMEOUT),
            true,
            None,
        ) {
            Ok(outcome) => outcome,
            Err(err) => {
                let _ = fs::remove_file(temp);
                return Err(err);
            }
        };
        if !outcome.downloaded {
            let _ = fs::remove_file(temp);
            return Err(XpmError::Database(format!(
                "mirror '{}' returned not-modified without a conditional request",
                mirror
            )));
        }
    }

    if let Err(err) = verify_remote_signature(temp, sig_url, sig_level, keyring_path, retries) {
        let _ = fs::remove_file(temp);
        return Err(err);
    }

    let digest = match sha256_hex_file(temp) {
        Ok(digest) => digest,
        Err(err) => {
            let _ = fs::remove_file(temp);
            return Err(err);
        }
    };

    Ok(PreparedMetadata {
        downloaded: true,
        outcome,
        digest: Some(digest),
    })
}

pub fn sync_repo_databases(
    repo: &Repository,
    arch: &str,
    sync_dir: &Path,
    retries: u32,
    default_database_sig_level: SigLevel,
    keyring_path: &Path,
) -> XpmResult<RepoSyncResult> {
    sync_repo_databases_with_options(
        repo,
        arch,
        sync_dir,
        retries,
        default_database_sig_level,
        keyring_path,
        SyncOptions::default(),
    )
}

pub fn sync_repo_databases_with_options(
    repo: &Repository,
    arch: &str,
    sync_dir: &Path,
    retries: u32,
    default_database_sig_level: SigLevel,
    keyring_path: &Path,
    options: SyncOptions,
) -> XpmResult<RepoSyncResult> {
    fs::create_dir_all(sync_dir)?;

    let db_dest = sync_dir.join(format!("{}.db", repo.name));
    let files_dest = sync_dir.join(format!("{}.files", repo.name));
    let db_temp = sync_dir.join(format!(".{}.db.part", repo.name));
    let files_temp = sync_dir.join(format!(".{}.files.part", repo.name));
    let db_meta = metadata_path(sync_dir, &repo.name, "db");
    let files_meta = metadata_path(sync_dir, &repo.name, "files");
    let sig_level = repo
        .database_sig_level
        .unwrap_or(default_database_sig_level);

    let mut last_error: Option<XpmError> = None;

    for server in &repo.server {
        let base = expand_repo_url(server, &repo.name, arch);
        let base = base.trim_end_matches('/');
        let db_url = format!("{base}/{}.db", repo.name);
        let db_sig_url = format!("{db_url}.sig");
        let files_url = format!("{base}/{}.files", repo.name);
        let files_sig_url = format!("{files_url}.sig");
        let files_force = options.force || files_database_dirty(sync_dir, &repo.name);

        let (db_result, files_result) = thread::scope(|scope| {
            let db_handle = scope.spawn(|| {
                download_metadata(
                    &db_url,
                    &db_sig_url,
                    &db_temp,
                    &db_dest,
                    &db_meta,
                    base,
                    retries,
                    sig_level,
                    keyring_path,
                    options.force,
                    true,
                )
            });
            let files_handle = options.need_files.then(|| {
                scope.spawn(|| {
                    download_metadata(
                        &files_url,
                        &files_sig_url,
                        &files_temp,
                        &files_dest,
                        &files_meta,
                        base,
                        retries,
                        sig_level,
                        keyring_path,
                        files_force,
                        false,
                    )
                })
            });
            (db_handle.join(), files_handle.map(|handle| handle.join()))
        });

        let db_prepared = match join_prepared(db_result) {
            Ok(prepared) => prepared,
            Err(err) => {
                let _ = fs::remove_file(&db_temp);
                if options.need_files {
                    let _ = fs::remove_file(&files_temp);
                    // The .files thread may have prepared a file from this
                    // mirror before the .db failed. Force a refresh from the
                    // mirror that eventually succeeds.
                    mark_files_dirty(sync_dir, &repo.name);
                }
                last_error = Some(err);
                continue;
            }
        };
        let db_downloaded = db_prepared.downloaded;

        if !db_downloaded && !db_dest.is_file() {
            let _ = fs::remove_file(&db_temp);
            if options.need_files {
                let _ = fs::remove_file(&files_temp);
            }
            last_error = Some(XpmError::Database(format!(
                "mirror '{}' reported '{}' as unchanged but no local database exists",
                base, repo.name
            )));
            continue;
        }

        if db_downloaded {
            if let Err(err) = publish_prepared(&db_prepared, &db_temp, &db_dest, &db_meta, base) {
                let _ = fs::remove_file(&db_temp);
                if options.need_files {
                    let _ = fs::remove_file(&files_temp);
                    mark_files_dirty(sync_dir, &repo.name);
                }
                last_error = Some(err);
                continue;
            }
        }

        let mut files_downloaded = false;
        let mut files_error: Option<XpmError> = None;

        if options.need_files {
            let mut files_prepared = None;
            if let Some(result) = files_result {
                match join_prepared(result) {
                    Ok(prepared) => files_prepared = Some(prepared),
                    Err(err) => files_error = Some(err),
                }
            }

            // Publish the file database only after the .db is valid.
            if let Some(prepared) = files_prepared.take() {
                if prepared.downloaded {
                    match publish_prepared(&prepared, &files_temp, &files_dest, &files_meta, base) {
                        Ok(()) => files_downloaded = true,
                        Err(err) => {
                            let _ = fs::remove_file(&files_temp);
                            files_error = Some(err);
                        }
                    }
                }
            }

            // A changed .db with an unchanged (or failed) .files would leave
            // the file database from a different repository revision. Also
            // force when a previous upgrade marked .files as stale.
            if (db_downloaded || files_force) && !files_downloaded {
                let _ = fs::remove_file(&files_temp);
                match download_metadata(
                    &files_url,
                    &files_sig_url,
                    &files_temp,
                    &files_dest,
                    &files_meta,
                    base,
                    retries,
                    sig_level,
                    keyring_path,
                    true,
                    false,
                ) {
                    Ok(prepared) if prepared.downloaded => {
                        match publish_prepared(
                            &prepared,
                            &files_temp,
                            &files_dest,
                            &files_meta,
                            base,
                        ) {
                            Ok(()) => {
                                files_downloaded = true;
                                files_error = None;
                            }
                            Err(err) => {
                                let _ = fs::remove_file(&files_temp);
                                files_error = Some(err);
                            }
                        }
                    }
                    Ok(_) => {
                        files_error = Some(XpmError::Database(format!(
                            "mirror '{}' returned not-modified while refreshing .files",
                            base
                        )));
                    }
                    Err(err) => files_error = Some(err),
                }
            }

            if files_downloaded {
                clear_files_dirty(sync_dir, &repo.name);
            } else if db_downloaded || files_error.is_some() {
                mark_files_dirty(sync_dir, &repo.name);
            } else {
                // Both databases were unchanged and verified locally.
                clear_files_dirty(sync_dir, &repo.name);
            }
        } else if db_downloaded {
            mark_files_dirty(sync_dir, &repo.name);
        }

        if let Some(err) = files_error {
            tracing::warn!(repo = %repo.name, error = %err, "failed to refresh .files database; keeping previous file list");
        }

        return Ok(RepoSyncResult {
            mirror: base.to_string(),
            db_downloaded,
            files_downloaded,
        });
    }

    Err(last_error.unwrap_or_else(|| {
        XpmError::Database(format!(
            "no usable mirror found for repository '{}'",
            repo.name
        ))
    }))
}
