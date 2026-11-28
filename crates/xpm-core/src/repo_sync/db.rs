//! Repository database synchronization.

use std::thread;

use super::*;

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct MetadataState {
    etag: Option<String>,
    last_modified: Option<String>,
}

fn metadata_path(sync_dir: &Path, repo: &str, suffix: &str) -> PathBuf {
    sync_dir.join(format!(".{}.{}.meta.json", repo, suffix))
}

fn read_condition(metadata_path: &Path, dest: &Path) -> Option<DownloadCondition> {
    if !dest.is_file() {
        return None;
    }
    let text = fs::read_to_string(metadata_path).ok()?;
    let state: MetadataState = serde_json::from_str(&text).ok()?;
    if state.etag.is_none() && state.last_modified.is_none() {
        return None;
    }
    Some(DownloadCondition {
        etag: state.etag,
        last_modified: state.last_modified,
    })
}

fn write_metadata(metadata_path: &Path, outcome: &DownloadOutcome) {
    let state = MetadataState {
        etag: outcome.etag.clone(),
        last_modified: outcome.last_modified.clone(),
    };
    if state.etag.is_none() && state.last_modified.is_none() {
        let _ = fs::remove_file(metadata_path);
        return;
    }
    if let Ok(text) = serde_json::to_string(&state) {
        let tmp = metadata_path.with_extension("tmp");
        if fs::write(&tmp, text).is_ok() {
            let _ = fs::rename(&tmp, metadata_path);
        }
    }
}

fn join_result(result: thread::Result<XpmResult<DownloadOutcome>>) -> XpmResult<DownloadOutcome> {
    match result {
        Ok(result) => result,
        Err(_) => Err(XpmError::Other("sync worker thread panicked".to_string())),
    }
}

fn verify_files(
    files_temp: &Path,
    files_sig_url: &str,
    sig_level: SigLevel,
    keyring_path: &Path,
    retries: u32,
) -> XpmResult<()> {
    verify_remote_signature(files_temp, files_sig_url, sig_level, keyring_path, retries)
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

        let db_condition = if options.force {
            None
        } else {
            read_condition(&db_meta, &db_dest)
        };
        let files_condition = if options.force || !options.need_files {
            None
        } else {
            read_condition(&files_meta, &files_dest)
        };

        let (db_result, files_result) = thread::scope(|scope| {
            let db_handle = scope.spawn(|| {
                download_with_retries_outcome(
                    &db_url,
                    &db_temp,
                    retries,
                    true,
                    None,
                    None,
                    Some(METADATA_TIMEOUT),
                    true,
                    db_condition.as_ref(),
                )
            });
            let files_handle = options.need_files.then(|| {
                scope.spawn(|| {
                    download_with_retries_outcome(
                        &files_url,
                        &files_temp,
                        retries,
                        false,
                        None,
                        None,
                        Some(METADATA_TIMEOUT),
                        true,
                        files_condition.as_ref(),
                    )
                })
            });
            (db_handle.join(), files_handle.map(|handle| handle.join()))
        });

        let db_outcome = match join_result(db_result) {
            Ok(outcome) => outcome,
            Err(err) => {
                let _ = fs::remove_file(&db_temp);
                if options.need_files {
                    let _ = fs::remove_file(&files_temp);
                }
                last_error = Some(err);
                continue;
            }
        };

        if !db_outcome.downloaded && !db_dest.is_file() {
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

        if db_outcome.downloaded {
            if let Err(err) =
                verify_remote_signature(&db_temp, &db_sig_url, sig_level, keyring_path, retries)
            {
                let _ = fs::remove_file(&db_temp);
                if options.need_files {
                    let _ = fs::remove_file(&files_temp);
                }
                last_error = Some(err);
                continue;
            }
            fs::rename(&db_temp, &db_dest)?;
            write_metadata(&db_meta, &db_outcome);
        }

        let mut files_downloaded = false;
        let mut files_error: Option<XpmError> = None;

        if options.need_files {
            if let Some(result) = files_result {
                match join_result(result) {
                    Ok(outcome) => {
                        if outcome.downloaded {
                            match verify_files(
                                &files_temp,
                                &files_sig_url,
                                sig_level,
                                keyring_path,
                                retries,
                            ) {
                                Ok(()) => {
                                    fs::rename(&files_temp, &files_dest)?;
                                    write_metadata(&files_meta, &outcome);
                                    files_downloaded = true;
                                }
                                Err(err) => {
                                    let _ = fs::remove_file(&files_temp);
                                    files_error = Some(err);
                                }
                            }
                        }
                    }
                    Err(err) => {
                        files_error = Some(err);
                    }
                }
            }

            // A new .db with an unchanged (304) or failed .files would leave
            // the file database from a different repository revision. Force a
            // fresh copy from the same mirror before accepting the new .db.
            if db_outcome.downloaded && !files_downloaded {
                let _ = fs::remove_file(&files_temp);
                match download_with_retries_outcome(
                    &files_url,
                    &files_temp,
                    retries,
                    false,
                    None,
                    None,
                    Some(METADATA_TIMEOUT),
                    true,
                    None,
                ) {
                    Ok(outcome) if outcome.downloaded => {
                        match verify_files(
                            &files_temp,
                            &files_sig_url,
                            sig_level,
                            keyring_path,
                            retries,
                        ) {
                            Ok(()) => {
                                fs::rename(&files_temp, &files_dest)?;
                                write_metadata(&files_meta, &outcome);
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
                            "mirror '{}' returned an unchanged .files without a conditional request",
                            base
                        )));
                    }
                    Err(err) => {
                        files_error = Some(err);
                    }
                }
            }
        }

        if let Some(err) = files_error {
            tracing::warn!(repo = %repo.name, error = %err, "failed to refresh .files database; keeping previous file list");
        }

        return Ok(RepoSyncResult {
            mirror: base.to_string(),
            db_downloaded: db_outcome.downloaded,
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
