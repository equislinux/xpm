//! Signature and checksum verification for remote artifacts.

use serde::{Deserialize, Serialize};

use super::*;

#[derive(Debug, Serialize, Deserialize)]
struct VerifiedSignature {
    package_sha256: String,
    signature_sha256: String,
    trust_store: String,
    trust_store_len: u64,
    trust_store_mtime_ns: u128,
}

fn verified_cache_path(sig_path: &Path) -> PathBuf {
    let mut path = sig_path.as_os_str().to_os_string();
    path.push(".verified");
    PathBuf::from(path)
}

/// The actual file gpg reads: a pacman-style homedir keybox wins over the
/// configured keyring file, matching `verify_file`'s selection logic.
fn trust_store_path(keyring_path: &Path) -> PathBuf {
    if let Some(dir) = keyring_path.parent() {
        for candidate in ["pubring.kbx", "pubring.gpg"] {
            let path = dir.join(candidate);
            if path.is_file() {
                return path;
            }
        }
    }
    keyring_path.to_path_buf()
}

fn trust_store_identity(keyring_path: &Path) -> Option<(String, u64, u128)> {
    let path = trust_store_path(keyring_path);
    let metadata = fs::metadata(&path).ok()?;
    let modified_ns = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    Some((
        path.to_string_lossy().into_owned(),
        metadata.len(),
        modified_ns,
    ))
}

fn verified_cache_matches(
    sig_path: &Path,
    artifact_path: &Path,
    keyring_path: &Path,
    expected_package_sha256: Option<&str>,
) -> bool {
    let Ok(text) = fs::read_to_string(verified_cache_path(sig_path)) else {
        return false;
    };
    let Ok(cache) = serde_json::from_str::<VerifiedSignature>(&text) else {
        return false;
    };
    let Some((trust_store, trust_store_len, trust_store_mtime_ns)) =
        trust_store_identity(keyring_path)
    else {
        return false;
    };
    if cache.trust_store != trust_store
        || cache.trust_store_len != trust_store_len
        || cache.trust_store_mtime_ns != trust_store_mtime_ns
    {
        return false;
    }

    let expected_package_sha256 = expected_package_sha256.filter(|value| !value.trim().is_empty());
    let package_sha256 = match expected_package_sha256 {
        Some(sha256) => sha256.to_string(),
        None => match sha256_hex_file(artifact_path) {
            Ok(sha256) => sha256,
            Err(_) => return false,
        },
    };
    let Ok(signature_sha256) = sha256_hex_file(sig_path) else {
        return false;
    };
    package_sha256.eq_ignore_ascii_case(&cache.package_sha256)
        && signature_sha256.eq_ignore_ascii_case(&cache.signature_sha256)
}

fn write_verified_cache(
    sig_path: &Path,
    artifact_path: &Path,
    keyring_path: &Path,
    expected_package_sha256: Option<&str>,
) {
    let Some((trust_store, trust_store_len, trust_store_mtime_ns)) =
        trust_store_identity(keyring_path)
    else {
        return;
    };
    let expected_package_sha256 = expected_package_sha256.filter(|value| !value.trim().is_empty());
    let package_sha256 = match expected_package_sha256 {
        Some(sha256) => sha256.to_string(),
        None => match sha256_hex_file(artifact_path) {
            Ok(sha256) => sha256,
            Err(_) => return,
        },
    };
    let Ok(signature_sha256) = sha256_hex_file(sig_path) else {
        return;
    };

    let cache = VerifiedSignature {
        package_sha256,
        signature_sha256,
        trust_store,
        trust_store_len,
        trust_store_mtime_ns,
    };
    if let Ok(text) = serde_json::to_string(&cache) {
        let marker = verified_cache_path(sig_path);
        let tmp = marker.with_extension("tmp");
        if fs::write(&tmp, text).is_ok() {
            let _ = fs::rename(&tmp, &marker);
        }
    }
}

/// Try the detached signature from each candidate mirror until one verifies.
/// A mirror can return a package while serving an empty/broken `.sig`.
pub fn verify_remote_signature_any(
    artifact_path: &Path,
    sig_urls: &[String],
    sig_level: SigLevel,
    keyring_path: &Path,
    retries: u32,
    expected_package_sha256: Option<&str>,
) -> XpmResult<()> {
    if sig_level == SigLevel::Never || sig_urls.is_empty() {
        return verify_remote_signature(
            artifact_path,
            sig_urls.first().map(String::as_str).unwrap_or(""),
            sig_level,
            keyring_path,
            retries,
        );
    }

    // A cached `.sig` that still verifies means the package did not change.
    // Verify it locally instead of forcing a network round-trip for every
    // already-cached package; if it is stale or corrupt, fall through to the
    // normal mirror download below.
    let cached_sig = signature_cache_path(artifact_path);
    if cached_sig.is_file() {
        if verified_cache_matches(
            &cached_sig,
            artifact_path,
            keyring_path,
            expected_package_sha256,
        ) {
            tracing::debug!(
                artifact = %artifact_path.display(),
                "using cached signature verification"
            );
            return Ok(());
        }

        if let Ok(VerifyOutcome::Good { key_id }) =
            verify_file(artifact_path, &cached_sig, keyring_path)
        {
            write_verified_cache(
                &cached_sig,
                artifact_path,
                keyring_path,
                expected_package_sha256,
            );
            tracing::debug!(
                artifact = %artifact_path.display(),
                key_id,
                "using cached signature"
            );
            return Ok(());
        }
        let _ = fs::remove_file(verified_cache_path(&cached_sig));
    }

    let mut last_error = None;
    let mut unique = Vec::new();
    for url in sig_urls {
        if !unique.contains(url) {
            unique.push(url.clone());
        }
    }
    for sig_url in &unique {
        match verify_remote_signature(
            artifact_path,
            sig_url,
            sig_level,
            keyring_path,
            retries.min(1),
        ) {
            Ok(()) => {
                let sig_path = signature_cache_path(artifact_path);
                write_verified_cache(
                    &sig_path,
                    artifact_path,
                    keyring_path,
                    expected_package_sha256,
                );
                return Ok(());
            }
            Err(err) => {
                tracing::warn!(
                    artifact = %artifact_path.display(),
                    sig_url,
                    error = %err,
                    "signature candidate failed; trying next mirror"
                );
                last_error = Some(err);
            }
        }
    }
    Err(last_error.unwrap_or_else(|| XpmError::SignatureError("no signature URL".into())))
}

pub fn verify_remote_signature(
    artifact_path: &Path,
    sig_url: &str,
    sig_level: SigLevel,
    keyring_path: &Path,
    retries: u32,
) -> XpmResult<()> {
    if sig_level == SigLevel::Never {
        return Ok(());
    }

    let sig_dest = signature_cache_path(artifact_path);
    // Optional signatures (the official Arch databases) should be attempted
    // once. Retrying every mirror for a file that is expected to be absent
    // only floods the log and slows sync.
    let attempts = if sig_level == SigLevel::Required {
        retries
    } else {
        1
    };

    let sig_warn = sig_level == SigLevel::Required;
    if let Err(err) = download_with_retries(
        sig_url,
        &sig_dest,
        attempts,
        true,
        None,
        None,
        Some(METADATA_TIMEOUT),
        sig_warn,
    ) {
        if sig_level == SigLevel::Required {
            return Err(XpmError::SignatureError(format!(
                "signature required but could not be downloaded from {sig_url}: {err}"
            )));
        }

        tracing::debug!(
            artifact = %artifact_path.display(),
            sig_url,
            error = %err,
            "signature unavailable in optional mode; continuing"
        );
        return Ok(());
    }

    let outcome = match verify_file(artifact_path, &sig_dest, keyring_path) {
        Ok(outcome) => outcome,
        Err(err) => {
            let _ = fs::remove_file(verified_cache_path(&sig_dest));
            if sig_level == SigLevel::Required {
                return Err(err);
            }
            tracing::debug!(
                artifact = %artifact_path.display(),
                error = %err,
                "signature check failed in optional mode; continuing"
            );
            return Ok(());
        }
    };

    match outcome {
        VerifyOutcome::Good { key_id } => {
            tracing::debug!(
                artifact = %artifact_path.display(),
                key_id,
                "signature verified"
            );
            Ok(())
        }
        VerifyOutcome::UnknownKey => {
            let _ = fs::remove_file(verified_cache_path(&sig_dest));
            Err(XpmError::SignatureError(format!(
                "signature for {} is valid but key is unknown",
                artifact_path.display()
            )))
        }
        VerifyOutcome::Bad { reason } => {
            let _ = fs::remove_file(verified_cache_path(&sig_dest));
            Err(XpmError::SignatureError(format!(
                "invalid signature for {}: {}",
                artifact_path.display(),
                reason
            )))
        }
    }
}

fn signature_cache_path(artifact_path: &Path) -> PathBuf {
    let file_name = artifact_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "artifact".to_string());
    artifact_path.with_file_name(format!("{file_name}.sig"))
}

/// Compute the SHA-256 of a file using a fixed-size buffer.
///
/// The file is read in chunks so a multi-gigabyte package does not have to fit
/// in memory just to validate it.
pub fn sha256_hex_file(path: &Path) -> XpmResult<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// Verify SHA-256 for a file if checksum metadata is available.
pub fn verify_sha256(path: &Path, expected_hex: &str) -> XpmResult<()> {
    let expected = expected_hex.trim();
    if expected.is_empty() {
        return Ok(());
    }

    let actual = sha256_hex_file(path)?;
    if actual.eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err(XpmError::Package(format!(
            "checksum mismatch for {}: expected {}, got {}",
            path.display(),
            expected,
            actual
        )))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn verified_cache_matches_only_unchanged_inputs() {
        let tmp = TempDir::new().expect("tmp");
        let artifact = tmp.path().join("package");
        let sig = tmp.path().join("package.sig");
        let keyring = tmp.path().join("trustedkeys.gpg");
        fs::write(&artifact, b"package").expect("artifact");
        fs::write(&sig, b"signature").expect("signature");
        fs::write(&keyring, b"keyring-v1").expect("keyring");

        assert!(!verified_cache_matches(&sig, &artifact, &keyring, None));
        write_verified_cache(&sig, &artifact, &keyring, None);
        assert!(verified_cache_matches(&sig, &artifact, &keyring, None));

        fs::write(&artifact, b"changed").expect("artifact");
        assert!(!verified_cache_matches(&sig, &artifact, &keyring, None));

        fs::write(&artifact, b"package").expect("artifact");
        write_verified_cache(&sig, &artifact, &keyring, None);
        fs::write(&sig, b"other-signature").expect("signature");
        assert!(!verified_cache_matches(&sig, &artifact, &keyring, None));

        fs::write(&sig, b"signature").expect("signature");
        write_verified_cache(&sig, &artifact, &keyring, None);
        fs::write(&keyring, b"keyring-v2-changed").expect("keyring");
        assert!(!verified_cache_matches(&sig, &artifact, &keyring, None));
    }
}
