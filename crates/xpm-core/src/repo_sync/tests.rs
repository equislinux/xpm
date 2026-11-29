use super::*;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

#[test]
fn expand_repo_url_substitutes_placeholders() {
    let url = expand_repo_url(
        "https://mirror.example.com/$repo/os/$arch",
        "core",
        "x86_64",
    );
    assert_eq!(url, "https://mirror.example.com/core/os/x86_64");
}

#[test]
fn local_file_repo_sync_downloads_db_and_files() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mirror = temp.path().join("mirror");
    let sync = temp.path().join("sync");
    fs::create_dir_all(&mirror).expect("create mirror dir");

    fs::write(mirror.join("core.db"), b"db-data").expect("write db");
    fs::write(mirror.join("core.files"), b"files-data").expect("write files");

    let repo = Repository {
        name: "core".to_string(),
        server: vec![format!("file://{}", mirror.display())],
        sig_level: None,
        database_sig_level: None,
    };

    let keyring = temp.path().join("trustedkeys.gpg");
    std::fs::write(&keyring, b"not-a-real-keyring").expect("write keyring placeholder");

    let result = sync_repo_databases(&repo, "x86_64", &sync, 2, SigLevel::Never, &keyring)
        .expect("sync repo");
    assert!(result.db_downloaded);
    assert!(result.files_downloaded);
    assert!(sync.join("core.db").exists());
    assert!(sync.join("core.files").exists());
}

#[test]
fn local_file_repo_sync_optional_sig_allows_missing_signature() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mirror = temp.path().join("mirror");
    let sync = temp.path().join("sync");
    fs::create_dir_all(&mirror).expect("create mirror dir");

    fs::write(mirror.join("core.db"), b"db-data").expect("write db");

    let repo = Repository {
        name: "core".to_string(),
        server: vec![format!("file://{}", mirror.display())],
        sig_level: Some(SigLevel::Optional),
        database_sig_level: None,
    };

    let keyring = temp.path().join("trustedkeys.gpg");
    let result = sync_repo_databases(&repo, "x86_64", &sync, 2, SigLevel::Optional, &keyring)
        .expect("sync repo should succeed without .sig in optional mode");

    assert!(result.db_downloaded);
    assert!(sync.join("core.db").exists());
}

#[test]
fn local_file_repo_sync_required_sig_fails_when_missing_signature() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mirror = temp.path().join("mirror");
    let sync = temp.path().join("sync");
    fs::create_dir_all(&mirror).expect("create mirror dir");

    fs::write(mirror.join("core.db"), b"db-data").expect("write db");

    let repo = Repository {
        name: "core".to_string(),
        server: vec![format!("file://{}", mirror.display())],
        sig_level: Some(SigLevel::Required),
        database_sig_level: Some(SigLevel::Required),
    };

    let keyring = temp.path().join("trustedkeys.gpg");
    let err = sync_repo_databases(&repo, "x86_64", &sync, 2, SigLevel::Optional, &keyring)
        .expect_err("sync must fail without .sig in required mode");

    let msg = format!("{err}");
    assert!(msg.contains("signature required"));
}

#[test]
fn local_file_repo_sync_required_sig_fails_on_invalid_signature() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mirror = temp.path().join("mirror");
    let sync = temp.path().join("sync");
    fs::create_dir_all(&mirror).expect("create mirror dir");

    fs::write(mirror.join("core.db"), b"db-data").expect("write db");
    fs::write(mirror.join("core.db.sig"), b"not-a-valid-signature").expect("write bad sig");

    let keyring = temp.path().join("trustedkeys.gpg");
    fs::write(&keyring, b"").expect("create keyring");

    let repo = Repository {
        name: "core".to_string(),
        server: vec![format!("file://{}", mirror.display())],
        sig_level: Some(SigLevel::Required),
        database_sig_level: Some(SigLevel::Required),
    };

    let err = sync_repo_databases(&repo, "x86_64", &sync, 2, SigLevel::Optional, &keyring)
        .expect_err("sync must fail with invalid signature in required mode");

    let msg = format!("{err}");
    assert!(msg.contains("signature verification failed"));
}

#[test]
fn local_file_package_verify_required_sig_fails_on_invalid_signature() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mirror = temp.path().join("mirror");
    let download_dir = temp.path().join("download");
    fs::create_dir_all(&mirror).expect("create mirror dir");
    fs::create_dir_all(&download_dir).expect("create download dir");

    let package_name = "xfetch-0.1.0-1-x86_64.xp";
    let package_dest = download_dir.join(package_name);
    fs::write(&package_dest, b"package-data").expect("write package");

    let sig_path = mirror.join(format!("{package_name}.sig"));
    fs::write(&sig_path, b"not-a-valid-signature").expect("write bad sig");

    let keyring = temp.path().join("trustedkeys.gpg");
    fs::write(&keyring, b"").expect("create keyring");

    let sig_url = format!("file://{}", sig_path.display());
    let err = verify_remote_signature(&package_dest, &sig_url, SigLevel::Required, &keyring, 2)
        .expect_err("install package verification must fail with invalid signature");

    let msg = format!("{err}");
    assert!(msg.contains("signature verification failed"));
}

#[test]
fn package_failover_uses_next_mirror_after_a_missing_file() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mirror = temp.path().join("mirror");
    fs::create_dir_all(&mirror).expect("create mirror dir");
    let package = mirror.join("demo-1.0-1-x86_64.pkg.tar.zst");
    fs::write(&package, b"payload").expect("write package");

    let missing = format!("file://{}", temp.path().join("missing.pkg").display());
    let good = format!("file://{}", package.display());
    let dest = temp.path().join("downloaded.pkg");

    let selected = download_first_available(&[missing, good.clone()], &dest, 3)
        .expect("second mirror should be used");
    assert_eq!(selected, good);
    assert_eq!(fs::read(dest).unwrap(), b"payload");
}

#[test]
fn checksum_failure_falls_over_to_the_next_mirror() {
    let temp = tempfile::tempdir().expect("tempdir");
    let bad = temp.path().join("bad.pkg");
    let good = temp.path().join("good.pkg");
    fs::write(&bad, b"<html>mirror error</html>").expect("write bad package");
    fs::write(&good, b"package-payload").expect("write good package");
    let expected = format!("{:x}", Sha256::digest(b"package-payload"));
    let dest = temp.path().join("download.pkg");

    let selected = download_first_available_checked(
        &[
            format!("file://{}", bad.display()),
            format!("file://{}", good.display()),
        ],
        &dest,
        1,
        Some(&expected),
    )
    .expect("corrupt mirror must be skipped");
    assert_eq!(selected, format!("file://{}", good.display()));
    assert_eq!(fs::read(dest).unwrap(), b"package-payload");
}

#[test]
fn package_candidates_do_not_use_homepage_for_arch_packages() {
    let repo = Repository {
        name: "extra".to_string(),
        server: vec!["https://mirror.example/$repo/os/$arch".to_string()],
        sig_level: None,
        database_sig_level: None,
    };
    let entry = RepoEntry {
        name: "brotli".to_string(),
        version: "1.2.1-1".to_string(),
        filename: Some("brotli-1.2.1-1-x86_64.pkg.tar.zst".to_string()),
        sha256sum: None,
        url: Some("https://github.com/google/brotli".to_string()),
        ..Default::default()
    };

    let candidates = package_download_candidates(&repo, "x86_64", &entry);
    assert_eq!(
        candidates,
        vec!["https://mirror.example/extra/os/x86_64/brotli-1.2.1-1-x86_64.pkg.tar.zst"]
    );
}

#[test]
fn package_candidates_include_server_and_github_release() {
    let repo = Repository {
        name: "x".to_string(),
        server: vec!["https://equislinux.github.io/x-repo/x/$arch".to_string()],
        sig_level: None,
        database_sig_level: None,
    };
    let entry = RepoEntry {
        name: "xfetch".to_string(),
        version: "0.1.0-1".to_string(),
        filename: Some("xfetch-0.1.0-1-x86_64.xp".to_string()),
        sha256sum: None,
        url: Some("https://github.com/xfetch-cli/xfetch".to_string()),
        ..Default::default()
    };

    let candidates = package_download_candidates(&repo, "x86_64", &entry);
    assert!(candidates
        .iter()
        .any(|u| u == "https://equislinux.github.io/x-repo/x/x86_64/xfetch-0.1.0-1-x86_64.xp"));
    assert!(candidates
            .iter()
            .any(|u| u == "https://github.com/xfetch-cli/xfetch/releases/download/xfetch-0.1.0-1/xfetch-0.1.0-1-x86_64.xp"));
}

#[derive(Clone)]
struct MirrorState {
    db: Vec<u8>,
    db_etag: String,
    files: Vec<u8>,
    files_etag: String,
    serve_db: bool,
    serve_files: bool,
}

#[derive(Debug, Clone)]
struct MirrorRequest {
    path: String,
    if_none_match: Option<String>,
}

struct HttpMirror {
    base_url: String,
    state: Arc<Mutex<MirrorState>>,
    requests: Arc<Mutex<Vec<MirrorRequest>>>,
}

impl HttpMirror {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let state = Arc::new(Mutex::new(MirrorState {
            db: b"db-v1".to_vec(),
            db_etag: "\"db-v1\"".to_string(),
            files: b"files-v1".to_vec(),
            files_etag: "\"files-v1\"".to_string(),
            serve_db: true,
            serve_files: true,
        }));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let server_state = Arc::clone(&state);
        let server_requests = Arc::clone(&requests);

        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else {
                    continue;
                };
                let mut buffer = [0u8; 8192];
                let read = stream.read(&mut buffer).unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..read]).into_owned();
                let path = request
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("/")
                    .to_string();
                let if_none_match = request.lines().skip(1).find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("if-none-match")
                        .then(|| value.trim().to_string())
                });
                server_requests
                    .lock()
                    .expect("requests")
                    .push(MirrorRequest {
                        path: path.clone(),
                        if_none_match: if_none_match.clone(),
                    });

                let state = server_state.lock().expect("state");
                let (body, etag) = if path.ends_with("/core.db") || path == "/core.db" {
                    if state.serve_db {
                        (Some(state.db.clone()), Some(state.db_etag.clone()))
                    } else {
                        (None, None)
                    }
                } else if path.ends_with("/core.files") || path == "/core.files" {
                    if state.serve_files {
                        (Some(state.files.clone()), Some(state.files_etag.clone()))
                    } else {
                        (None, None)
                    }
                } else {
                    (None, None)
                };
                drop(state);

                let response = match (body, etag) {
                    (Some(body), Some(etag)) => {
                        if if_none_match.as_deref() == Some(etag.as_str()) {
                            format!(
                                "HTTP/1.1 304 Not Modified\r\nETag: {etag}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                            )
                            .into_bytes()
                        } else {
                            let mut response = format!(
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: {etag}\r\nConnection: close\r\n\r\n",
                                body.len()
                            )
                            .into_bytes();
                            response.extend_from_slice(&body);
                            response
                        }
                    }
                    _ => {
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                            .to_vec()
                    }
                };
                let _ = stream.write_all(&response);
            }
        });

        Self {
            base_url: format!("http://127.0.0.1:{port}"),
            state,
            requests,
        }
    }

    fn set_db(&self, body: &[u8], etag: &str) {
        let mut state = self.state.lock().expect("state");
        state.db = body.to_vec();
        state.db_etag = etag.to_string();
    }

    fn set_files(&self, body: &[u8], etag: &str) {
        let mut state = self.state.lock().expect("state");
        state.files = body.to_vec();
        state.files_etag = etag.to_string();
    }

    fn set_serve_db(&self, serve: bool) {
        self.state.lock().expect("state").serve_db = serve;
    }

    fn set_serve_files(&self, serve: bool) {
        self.state.lock().expect("state").serve_files = serve;
    }

    fn take_requests(&self) -> Vec<MirrorRequest> {
        std::mem::take(&mut *self.requests.lock().expect("requests"))
    }
}

fn http_repo(mirror: &HttpMirror) -> Repository {
    Repository {
        name: "core".to_string(),
        server: vec![mirror.base_url.clone()],
        sig_level: None,
        database_sig_level: None,
    }
}

fn sync_options(force: bool, need_files: bool) -> SyncOptions {
    SyncOptions { force, need_files }
}

#[test]
fn http_sync_reuses_unchanged_databases_and_force_bypasses_validators() {
    let mirror = HttpMirror::start();
    let temp = tempfile::tempdir().expect("tempdir");
    let sync = temp.path().join("sync");
    let keyring = temp.path().join("trustedkeys.gpg");
    std::fs::write(&keyring, b"not-a-real-keyring").expect("keyring");
    let repo = http_repo(&mirror);

    let first = sync_repo_databases_with_options(
        &repo,
        "x86_64",
        &sync,
        1,
        SigLevel::Never,
        &keyring,
        sync_options(false, true),
    )
    .expect("first sync");
    assert!(first.db_downloaded);
    assert!(first.files_downloaded);
    assert!(sync.join("core.db").is_file());
    assert!(sync.join("core.files").is_file());
    let first_requests = mirror.take_requests();
    assert_eq!(first_requests.len(), 2, "{first_requests:?}");
    assert!(first_requests
        .iter()
        .all(|request| request.if_none_match.is_none()));

    let second = sync_repo_databases_with_options(
        &repo,
        "x86_64",
        &sync,
        1,
        SigLevel::Never,
        &keyring,
        sync_options(false, true),
    )
    .expect("second sync");
    assert!(!second.db_downloaded);
    assert!(!second.files_downloaded);
    let second_requests = mirror.take_requests();
    assert_eq!(second_requests.len(), 2, "{second_requests:?}");
    assert!(second_requests
        .iter()
        .all(|request| request.if_none_match.is_some()));

    let forced = sync_repo_databases_with_options(
        &repo,
        "x86_64",
        &sync,
        1,
        SigLevel::Never,
        &keyring,
        sync_options(true, true),
    )
    .expect("forced sync");
    assert!(forced.db_downloaded);
    assert!(forced.files_downloaded);
    let forced_requests = mirror.take_requests();
    assert_eq!(forced_requests.len(), 2, "{forced_requests:?}");
    assert!(forced_requests
        .iter()
        .all(|request| request.if_none_match.is_none()));
}

#[test]
fn http_sync_forces_files_when_the_database_changed() {
    let mirror = HttpMirror::start();
    let temp = tempfile::tempdir().expect("tempdir");
    let sync = temp.path().join("sync");
    let keyring = temp.path().join("trustedkeys.gpg");
    std::fs::write(&keyring, b"not-a-real-keyring").expect("keyring");
    let repo = http_repo(&mirror);

    sync_repo_databases_with_options(
        &repo,
        "x86_64",
        &sync,
        1,
        SigLevel::Never,
        &keyring,
        sync_options(false, true),
    )
    .expect("first sync");
    mirror.take_requests();

    mirror.set_db(b"db-v2", "\"db-v2\"");
    let second = sync_repo_databases_with_options(
        &repo,
        "x86_64",
        &sync,
        1,
        SigLevel::Never,
        &keyring,
        sync_options(false, true),
    )
    .expect("second sync");
    assert!(second.db_downloaded);
    assert!(second.files_downloaded);

    let requests = mirror.take_requests();
    assert_eq!(
        requests
            .iter()
            .filter(|request| request.path.ends_with("/core.db"))
            .count(),
        1,
        "{requests:?}"
    );
    let files_requests: Vec<&MirrorRequest> = requests
        .iter()
        .filter(|request| request.path.ends_with("/core.files"))
        .collect();
    assert_eq!(files_requests.len(), 2, "{requests:?}");
    assert_eq!(
        files_requests[0].if_none_match.as_deref(),
        Some("\"files-v1\"")
    );
    assert_eq!(files_requests[1].if_none_match, None);
}

#[test]
fn sync_can_skip_the_files_database() {
    let mirror = HttpMirror::start();
    mirror.set_serve_files(false);
    let temp = tempfile::tempdir().expect("tempdir");
    let sync = temp.path().join("sync");
    let keyring = temp.path().join("trustedkeys.gpg");
    std::fs::write(&keyring, b"not-a-real-keyring").expect("keyring");
    let repo = http_repo(&mirror);

    let result = sync_repo_databases_with_options(
        &repo,
        "x86_64",
        &sync,
        1,
        SigLevel::Never,
        &keyring,
        sync_options(false, false),
    )
    .expect("db-only sync");
    assert!(result.db_downloaded);
    assert!(!result.files_downloaded);
    let requests = mirror.take_requests();
    assert_eq!(requests.len(), 1, "{requests:?}");
    assert!(requests[0].path.ends_with("/core.db"));
}

#[test]
fn http_sync_redownloads_when_a_304_local_file_is_corrupt() {
    let mirror = HttpMirror::start();
    let temp = tempfile::tempdir().expect("tempdir");
    let sync = temp.path().join("sync");
    let keyring = temp.path().join("trustedkeys.gpg");
    std::fs::write(&keyring, b"not-a-real-keyring").expect("keyring");
    let repo = http_repo(&mirror);

    sync_repo_databases_with_options(
        &repo,
        "x86_64",
        &sync,
        1,
        SigLevel::Never,
        &keyring,
        sync_options(false, true),
    )
    .expect("first sync");
    mirror.take_requests();

    std::fs::write(sync.join("core.db"), b"corrupt-local-db").expect("corrupt db");
    let result = sync_repo_databases_with_options(
        &repo,
        "x86_64",
        &sync,
        1,
        SigLevel::Never,
        &keyring,
        sync_options(false, true),
    )
    .expect("second sync");
    assert!(result.db_downloaded);
    assert_eq!(
        std::fs::read_to_string(sync.join("core.db")).expect("db"),
        "db-v1"
    );

    let requests = mirror.take_requests();
    let db_requests: Vec<&MirrorRequest> = requests
        .iter()
        .filter(|request| request.path.ends_with("/core.db"))
        .collect();
    assert!(
        db_requests
            .iter()
            .any(|request| request.if_none_match.is_none()),
        "a corrupt local db must be downloaded again: {requests:?}"
    );
}

#[test]
fn http_sync_does_not_send_validators_to_a_different_mirror() {
    let mirror_a = HttpMirror::start();
    let mirror_b = HttpMirror::start();
    let temp = tempfile::tempdir().expect("tempdir");
    let sync = temp.path().join("sync");
    let keyring = temp.path().join("trustedkeys.gpg");
    std::fs::write(&keyring, b"not-a-real-keyring").expect("keyring");

    sync_repo_databases_with_options(
        &http_repo(&mirror_a),
        "x86_64",
        &sync,
        1,
        SigLevel::Never,
        &keyring,
        sync_options(false, true),
    )
    .expect("first sync");
    mirror_a.take_requests();

    let mut repo = http_repo(&mirror_b);
    repo.server = vec![mirror_b.base_url.clone()];
    let result = sync_repo_databases_with_options(
        &repo,
        "x86_64",
        &sync,
        1,
        SigLevel::Never,
        &keyring,
        sync_options(false, true),
    )
    .expect("second mirror sync");
    assert!(result.db_downloaded);

    let requests = mirror_b.take_requests();
    assert!(!requests.is_empty());
    assert!(
        requests
            .iter()
            .all(|request| request.if_none_match.is_none()),
        "validators must not cross mirrors: {requests:?}"
    );
}

#[test]
fn sync_marks_files_dirty_and_forces_a_refresh() {
    let mirror = HttpMirror::start();
    let temp = tempfile::tempdir().expect("tempdir");
    let sync = temp.path().join("sync");
    let keyring = temp.path().join("trustedkeys.gpg");
    std::fs::write(&keyring, b"not-a-real-keyring").expect("keyring");
    let repo = http_repo(&mirror);

    sync_repo_databases_with_options(
        &repo,
        "x86_64",
        &sync,
        1,
        SigLevel::Never,
        &keyring,
        sync_options(false, true),
    )
    .expect("first sync");
    mirror.take_requests();

    mirror.set_db(b"db-v2", "\"db-v2\"");
    mirror.set_files(b"files-v2", "\"files-v2\"");
    let db_only = sync_repo_databases_with_options(
        &repo,
        "x86_64",
        &sync,
        1,
        SigLevel::Never,
        &keyring,
        sync_options(false, false),
    )
    .expect("db-only sync");
    assert!(db_only.db_downloaded);
    assert!(files_database_dirty(&sync, "core"));
    assert_eq!(
        std::fs::read_to_string(sync.join("core.files")).expect("files"),
        "files-v1"
    );

    let refreshed = sync_repo_databases_with_options(
        &repo,
        "x86_64",
        &sync,
        1,
        SigLevel::Never,
        &keyring,
        sync_options(false, true),
    )
    .expect("files refresh");
    assert!(!refreshed.db_downloaded);
    assert!(refreshed.files_downloaded);
    assert!(!files_database_dirty(&sync, "core"));
    assert_eq!(
        std::fs::read_to_string(sync.join("core.files")).expect("files"),
        "files-v2"
    );
}
#[test]
fn files_are_not_published_when_the_database_fails() {
    let mirror = HttpMirror::start();
    let temp = tempfile::tempdir().expect("tempdir");
    let sync = temp.path().join("sync");
    let keyring = temp.path().join("trustedkeys.gpg");
    std::fs::write(&keyring, b"not-a-real-keyring").expect("keyring");
    let repo = http_repo(&mirror);

    sync_repo_databases_with_options(
        &repo,
        "x86_64",
        &sync,
        1,
        SigLevel::Never,
        &keyring,
        sync_options(false, true),
    )
    .expect("first sync");
    let original_files = std::fs::read(sync.join("core.files")).expect("files");

    mirror.set_serve_db(false);
    mirror.set_files(b"files-v2", "\"files-v2\"");
    let error = sync_repo_databases_with_options(
        &repo,
        "x86_64",
        &sync,
        1,
        SigLevel::Never,
        &keyring,
        sync_options(false, true),
    )
    .expect_err("db failure must fail the sync");
    assert!(error.to_string().contains("404"), "{error}");
    assert_eq!(
        std::fs::read(sync.join("core.files")).expect("files"),
        original_files,
        "a failed .db must not publish the parallel .files download"
    );
    assert!(files_database_dirty(&sync, "core"));

    mirror.set_serve_db(true);
    let recovered = sync_repo_databases_with_options(
        &repo,
        "x86_64",
        &sync,
        1,
        SigLevel::Never,
        &keyring,
        sync_options(false, true),
    )
    .expect("recovery sync");
    assert!(recovered.files_downloaded);
    assert!(!files_database_dirty(&sync, "core"));
    assert_eq!(
        std::fs::read(sync.join("core.files")).expect("files"),
        b"files-v2"
    );
}
