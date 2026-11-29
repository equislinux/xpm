//! Single-transfer implementation: HTTP/file copy, atomic writes and temp names.

use super::*;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Default)]
pub(super) struct DownloadCondition {
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct DownloadOutcome {
    pub downloaded: bool,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

pub(super) fn download_once_conditional(
    url: &str,
    dest: &Path,
    show_progress: bool,
    tracker: Option<&ParallelDownloadProgress>,
    expected_sha256: Option<&str>,
    timeout: Option<Duration>,
    condition: Option<&DownloadCondition>,
) -> XpmResult<DownloadOutcome> {
    let expected_sha256 = expected_sha256.filter(|expected| !expected.trim().is_empty());
    if let Some(path) = local_file_path(url) {
        tracing::debug!(url, source = %path.display(), "syncing database from local file mirror");
        copy_local_file(&path, dest, tracker)?;
        if let Some(expected) = expected_sha256 {
            if let Err(err) = verify_sha256(dest, expected) {
                let _ = fs::remove_file(dest);
                return Err(err);
            }
        }
        return Ok(DownloadOutcome {
            downloaded: true,
            ..DownloadOutcome::default()
        });
    }

    let mut request = http_client().get(url);
    if let Some(timeout) = timeout {
        request = request.timeout(timeout);
    }
    if let Some(condition) = condition {
        if let Some(etag) = condition.etag.as_deref() {
            request = request.header(reqwest::header::IF_NONE_MATCH, etag);
        } else if let Some(last_modified) = condition.last_modified.as_deref() {
            request = request.header(reqwest::header::IF_MODIFIED_SINCE, last_modified);
        }
    }

    let response = request
        .send()
        .map_err(|e| XpmError::Database(format!("{url}: {e}")))?;

    if response.status() == reqwest::StatusCode::NOT_MODIFIED {
        tracing::debug!(url, "remote metadata is not modified");
        return Ok(DownloadOutcome {
            downloaded: false,
            etag: condition.and_then(|condition| condition.etag.clone()),
            last_modified: condition.and_then(|condition| condition.last_modified.clone()),
        });
    }

    let mut response = response
        .error_for_status()
        .map_err(|e| XpmError::Database(format!("{url}: {e}")))?;
    let etag = response
        .headers()
        .get(reqwest::header::ETAG)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let last_modified = response
        .headers()
        .get(reqwest::header::LAST_MODIFIED)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }

    let total = response.content_length();
    if let (Some(total), Some(tracker)) = (total, tracker) {
        tracker.add_total(total);
    }
    let temp_path = unique_temp_path(dest);
    let result = (|| -> XpmResult<()> {
        let mut file = fs::File::create(&temp_path)?;
        let mut hasher = expected_sha256.map(|_| Sha256::new());
        let mut downloaded: u64 = 0;
        let mut buffer = [0u8; 65536];
        let mut next_report: u64 = 25;
        let mut progress = show_progress.then(|| DownloadProgress::new(dest));
        let mut last_percent: Option<u64> = None;

        loop {
            let n = response
                .read(&mut buffer)
                .map_err(|e| XpmError::Database(format!("{url}: {e}")))?;
            if n == 0 {
                break;
            }

            file.write_all(&buffer[..n])?;
            if let Some(hasher) = hasher.as_mut() {
                hasher.update(&buffer[..n]);
            }
            downloaded += n as u64;
            if let Some(tracker) = tracker {
                tracker.add_downloaded(n as u64);
            }

            if let Some(total) = total {
                let percent = percentage(downloaded, total);
                if last_percent != Some(percent) {
                    if let Some(progress) = progress.as_mut() {
                        progress.update(downloaded, total);
                    }
                    last_percent = Some(percent);
                }
                if percent >= next_report {
                    tracing::debug!(url, downloaded, total, percent, "download progress");
                    next_report = (next_report + 25).min(100);
                }
            }
        }

        file.flush()?;
        // Verify before publishing the file: a concurrent downloader or a
        // broken mirror must never replace a valid cache entry with bad bytes.
        // The hash is computed while streaming, so the package is not read a
        // second time just to validate it.
        if let (Some(expected), Some(hasher)) = (expected_sha256, hasher) {
            let expected = expected.trim();
            let actual = format!("{:x}", hasher.finalize());
            if !actual.eq_ignore_ascii_case(expected) {
                return Err(XpmError::Package(format!(
                    "checksum mismatch for {}: expected {}, got {}",
                    dest.display(),
                    expected,
                    actual
                )));
            }
        }
        fs::rename(&temp_path, dest)?;
        if let (Some(total), Some(progress)) = (total, progress.as_mut()) {
            progress.finish(downloaded, total);
        }
        tracing::debug!(url, downloaded, dest = %dest.display(), "download complete");
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    result?;
    Ok(DownloadOutcome {
        downloaded: true,
        etag,
        last_modified,
    })
}

fn local_file_path(url: &str) -> Option<PathBuf> {
    let raw = url.strip_prefix("file://")?;
    if raw.is_empty() {
        return None;
    }
    Some(PathBuf::from(raw))
}

fn copy_local_file(
    source: &Path,
    dest: &Path,
    progress: Option<&ParallelDownloadProgress>,
) -> XpmResult<()> {
    let mut input = fs::File::open(source)?;
    let len = input.metadata().map(|metadata| metadata.len()).unwrap_or(0);
    if let Some(progress) = progress {
        progress.add_total(len);
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }

    let temp_path = unique_temp_path(dest);
    let result = (|| -> XpmResult<()> {
        let mut output = fs::File::create(&temp_path)?;
        let mut buffer = [0u8; 65536];
        loop {
            let read = input.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            output.write_all(&buffer[..read])?;
            if let Some(progress) = progress {
                progress.add_downloaded(read as u64);
            }
        }
        output.flush()?;
        fs::rename(&temp_path, dest)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    result?;

    if io::stderr().is_terminal() {
        let label = dest
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "download".to_string());
        eprintln!("{label} (local copy, {})", format_mib(len));
    }

    Ok(())
}

/// Unique temp name so concurrent xpm/chroot processes can download the same
/// package without sharing a `.part` file.
fn unique_temp_path(dest: &Path) -> PathBuf {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    dest.with_extension(format!("part.{}.{nanos}", std::process::id()))
}
