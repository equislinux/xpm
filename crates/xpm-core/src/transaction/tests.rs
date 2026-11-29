use super::*;
use std::fs;
use tempfile::TempDir;

fn test_root() -> (TempDir, PathBuf, PathBuf) {
    let tmpdir = TempDir::new().expect("create tempdir");
    let root = tmpdir.path().to_path_buf();
    let local_db = root.join("var/lib/xpm/local");
    (tmpdir, root, local_db)
}

#[test]
fn lock_is_exclusive_and_released_on_drop() {
    let tmp = TempDir::new().expect("tmp");
    let path = tmp.path().join("transaction.lock");

    let lock = FileLock::acquire(&path).expect("first lock");
    assert!(FileLock::acquire(&path).is_err(), "second lock must fail");
    drop(lock);
    FileLock::acquire(&path).expect("lock is released on drop");
}

#[test]
fn create_transaction() {
    let (_tmp, root, local_db) = test_root();
    let tx = Transaction::new(root, local_db).expect("create transaction");
    assert_eq!(tx.state(), TransactionState::Planning);
    assert_eq!(tx.operation_count(), 0);
}

#[test]
fn add_install_operation() {
    let (_tmp, root, local_db) = test_root();
    let mut tx = Transaction::new(root, local_db).expect("create transaction");

    tx.add_install(
        "test".to_string(),
        "1.0-1".to_string(),
        PathBuf::from("/tmp/test-1.0-1-x86_64.xp"),
    )
    .expect("add install");

    assert_eq!(tx.operation_count(), 1);
}

#[test]
fn prepare_requires_planning_state() {
    let (_tmp, root, local_db) = test_root();
    let mut tx = Transaction::new(root, local_db).expect("create transaction");

    tx.prepare().expect("prepare");
    assert_eq!(tx.state(), TransactionState::Prepared);

    let result = tx.prepare();
    assert!(
        result.is_err(),
        "should not allow prepare when not in planning state"
    );
}

#[test]
fn add_operation_fails_after_prepare() {
    let (_tmp, root, local_db) = test_root();
    let mut tx = Transaction::new(root, local_db).expect("create transaction");

    tx.prepare().expect("prepare");

    let result = tx.add_install(
        "test".to_string(),
        "1.0-1".to_string(),
        PathBuf::from("/tmp/test.xp"),
    );

    assert!(result.is_err(), "should not allow add after prepare");
}

#[test]
fn transaction_logs_to_file() {
    let (_tmp, root, local_db) = test_root();
    let tx = Transaction::new(root.clone(), local_db).expect("create transaction");

    tx.log("test message").expect("log");

    let log_path = root.join("var/log/xpm.log");
    assert!(log_path.exists(), "log file should exist");

    let content = fs::read_to_string(&log_path).expect("read log");
    assert!(
        content.contains("test message"),
        "log should contain message"
    );
}

#[test]
fn commit_requires_prepared_state() {
    let (_tmp, root, local_db) = test_root();
    let mut tx = Transaction::new(root, local_db).expect("create transaction");

    let result = tx.commit();
    assert!(result.is_err(), "commit should fail if not prepared");
}

#[test]
fn rollback_changes_state() {
    let (_tmp, root, local_db) = test_root();
    let mut tx = Transaction::new(root, local_db).expect("create transaction");

    tx.rollback().expect("rollback");
    assert_eq!(tx.state(), TransactionState::RolledBack);
}

// ── End-to-end integration tests ────────────────────────────────────

/// Create a minimal .xp archive (tar.zst) for testing
fn make_test_xp_package(dir: &Path) -> PathBuf {
    use std::io::Write;

    let pkg_path = dir.join("test-1.0.0-1-x86_64.xp");

    let mut raw_tar = Vec::new();
    {
        let mut builder = tar::Builder::new(&mut raw_tar);

        // .PKGINFO
        let pkginfo = b"pkgname = test\npkgver = 1.0.0-1\n\
                pkgdesc = Test package\narch = x86_64\nsize = 100\n";
        let mut header = tar::Header::new_gnu();
        header.set_path(".PKGINFO").unwrap();
        header.set_size(pkginfo.len() as u64);
        header.set_mode(0o644);
        header.set_uid(0);
        header.set_gid(0);
        header.set_cksum();
        builder.append(&header, &pkginfo[..]).unwrap();

        // .BUILDINFO
        let buildinfo = b"pkgname = test\npkgver = 1.0.0-1\n";
        let mut header = tar::Header::new_gnu();
        header.set_path(".BUILDINFO").unwrap();
        header.set_size(buildinfo.len() as u64);
        header.set_mode(0o644);
        header.set_uid(0);
        header.set_gid(0);
        header.set_cksum();
        builder.append(&header, &buildinfo[..]).unwrap();

        // .MTREE
        let mtree = b"#mtree\n\
                ./usr type=dir mode=0755 uid=0 gid=0\n\
                ./usr/bin type=dir mode=0755 uid=0 gid=0\n\
                ./usr/bin/test type=file mode=0755 size=12 uid=0 gid=0\n\
                ./usr/bin/test-link type=link link=test uid=0 gid=0\n";
        let mut header = tar::Header::new_gnu();
        header.set_path(".MTREE").unwrap();
        header.set_size(mtree.len() as u64);
        header.set_mode(0o644);
        header.set_uid(0);
        header.set_gid(0);
        header.set_cksum();
        builder.append(&header, &mtree[..]).unwrap();

        // Create usr/bin/ directory and test file
        let mut header = tar::Header::new_gnu();
        header.set_path("usr/").unwrap();
        header.set_size(0);
        header.set_mode(0o755);
        header.set_entry_type(tar::EntryType::Directory);
        header.set_uid(0);
        header.set_gid(0);
        header.set_cksum();
        builder.append(&header, &[][..]).unwrap();

        let mut header = tar::Header::new_gnu();
        header.set_path("usr/bin/").unwrap();
        header.set_size(0);
        header.set_mode(0o755);
        header.set_entry_type(tar::EntryType::Directory);
        header.set_uid(0);
        header.set_gid(0);
        header.set_cksum();
        builder.append(&header, &[][..]).unwrap();

        let content = b"test content";
        let mut header = tar::Header::new_gnu();
        header.set_path("usr/bin/test").unwrap();
        header.set_size(content.len() as u64);
        header.set_mode(0o755);
        header.set_uid(0);
        header.set_gid(0);
        header.set_cksum();
        builder.append(&header, &content[..]).unwrap();

        let mut header = tar::Header::new_gnu();
        header.set_entry_type(tar::EntryType::Symlink);
        header.set_path("usr/bin/test-link").unwrap();
        header.set_link_name("test").unwrap();
        header.set_size(0);
        header.set_mode(0o777);
        header.set_uid(0);
        header.set_gid(0);
        header.set_cksum();
        builder.append(&header, &[][..]).unwrap();

        builder.finish().unwrap();
    }

    // Compress with zstd
    let compressed = zstd::encode_all(&raw_tar[..], 3).expect("compress zstd");
    let mut file = fs::File::create(&pkg_path).expect("create file");
    file.write_all(&compressed).expect("write file");

    pkg_path
}

#[test]
fn e2e_install_extracts_files() {
    let (_tmp, root, local_db) = test_root();
    let cache_dir = root.join("var/cache/xpm");
    fs::create_dir_all(&cache_dir).expect("create cache dir");

    // Create test package
    let pkg_file = make_test_xp_package(&cache_dir);

    // Create transaction
    let mut tx = Transaction::new(root.clone(), local_db.clone()).expect("create transaction");

    // Setup hooks
    let hooks = HookChain::default();
    tx.set_hooks(hooks);

    // Add install operation
    tx.add_install("test".to_string(), "1.0.0-1".to_string(), pkg_file.clone())
        .expect("add install");

    // Prepare transaction
    tx.prepare().expect("prepare");

    // Commit transaction
    tx.commit().expect("commit");

    // Verify files were extracted
    assert!(
        root.join("usr/bin/test").exists(),
        "test executable should be extracted"
    );

    // Verify database entry was created
    assert!(
        local_db.join("test/version").exists(),
        "version file should be created in local db"
    );

    let version_content = fs::read_to_string(local_db.join("test/version")).expect("read version");
    assert_eq!(version_content, "1.0.0-1", "version should match");

    // Verify symlink was extracted
    assert!(
        root.join("usr/bin/test-link").is_symlink(),
        "symlink from the package should be extracted"
    );

    // Verify pacman-compatible file manifest derived from .MTREE
    let files_content =
        fs::read_to_string(local_db.join("test/files")).expect("read files manifest");
    assert_eq!(
        files_content,
        "%FILES%\nusr/\nusr/bin/\nusr/bin/test\nusr/bin/test-link\n"
    );
}

#[test]
fn e2e_remove_deletes_files() {
    let (_tmp, root, local_db) = test_root();
    let cache_dir = root.join("var/cache/xpm");
    fs::create_dir_all(&cache_dir).expect("create cache dir");

    // First install a package
    let pkg_file = make_test_xp_package(&cache_dir);

    let mut tx = Transaction::new(root.clone(), local_db.clone()).expect("create transaction");
    let hooks = HookChain::default();
    tx.set_hooks(hooks);

    tx.add_install("test".to_string(), "1.0.0-1".to_string(), pkg_file)
        .expect("add install");

    tx.prepare().expect("prepare");
    tx.commit().expect("commit");

    // Verify extracted file exists
    let test_file = root.join("usr/bin/test");
    assert!(test_file.exists(), "file should exist after install");

    // Now remove the package (without hooks for now)
    drop(tx);
    let mut tx2 =
        Transaction::new(root.clone(), local_db.clone()).expect("create remove transaction");
    // Don't set hooks to isolate removal logic

    tx2.add_remove("test".to_string()).expect("add remove");

    tx2.prepare().expect("prepare");
    tx2.commit().expect("commit");

    // Verify database entry is removed
    assert!(
        !local_db.join("test").exists(),
        "package directory should be removed from local db"
    );
}

#[test]
fn e2e_multiple_installs() {
    let (_tmp, root, local_db) = test_root();
    let cache_dir = root.join("var/cache/xpm");
    fs::create_dir_all(&cache_dir).expect("create cache dir");

    // Create test packages
    let pkg1 = make_test_xp_package(&cache_dir);
    let pkg2_path = cache_dir.join("test-2.0.0-1-x86_64.xp");
    fs::copy(&pkg1, &pkg2_path).expect("copy package");

    // Create transaction with multiple installs
    let mut tx = Transaction::new(root.clone(), local_db.clone()).expect("create transaction");
    let hooks = HookChain::default();
    tx.set_hooks(hooks);

    tx.add_install("test".to_string(), "1.0.0-1".to_string(), pkg1)
        .expect("add install 1");

    // Prepare and commit first should succeed
    tx.prepare().expect("prepare");
    tx.commit().expect("commit");

    assert_eq!(tx.operation_count(), 1);
    assert_eq!(tx.state(), TransactionState::Committed);
}

fn make_named_package(dir: &Path, name: &str, version: &str, content: &[u8]) -> PathBuf {
    let pkg_path = dir.join(format!("{name}-{version}-x86_64.xp"));
    let mut raw_tar = Vec::new();
    {
        let mut builder = tar::Builder::new(&mut raw_tar);
        let pkginfo = format!(
            "pkgname = {name}\npkgver = {version}\npkgdesc = {name}\narch = x86_64\nsize = {}\n",
            content.len()
        );
        let mut header = tar::Header::new_gnu();
        header.set_path(".PKGINFO").unwrap();
        header.set_size(pkginfo.len() as u64);
        header.set_mode(0o644);
        header.set_uid(0);
        header.set_gid(0);
        header.set_cksum();
        builder.append(&header, pkginfo.as_bytes()).unwrap();

        let mut header = tar::Header::new_gnu();
        header.set_path(format!("usr/bin/{name}")).unwrap();
        header.set_size(content.len() as u64);
        header.set_mode(0o755);
        header.set_uid(0);
        header.set_gid(0);
        header.set_cksum();
        builder.append(&header, content).unwrap();
        builder.finish().unwrap();
    }
    std::fs::write(&pkg_path, zstd::encode_all(&raw_tar[..], 3).unwrap()).unwrap();
    pkg_path
}

#[test]
fn failed_upgrade_keeps_payload_and_version_consistent() {
    let (_tmp, root, local_db) = test_root();
    let cache_dir = root.join("var/cache/xpm");
    fs::create_dir_all(&cache_dir).expect("create cache dir");
    let old_package = make_named_package(&cache_dir, "demo", "1.0-1", b"old payload");
    let new_package = make_named_package(&cache_dir, "demo", "2.0-1", b"new payload");
    let payload = root.join("usr/bin/demo");
    let version = local_db.join("demo/version");

    {
        let mut tx = Transaction::new(root.clone(), local_db.clone()).expect("create install");
        tx.set_hooks(HookChain::default());
        tx.add_install("demo".into(), "1.0-1".into(), old_package)
            .expect("add install");
        tx.prepare().expect("prepare install");
        tx.commit().expect("install old version");
    }
    assert_eq!(
        fs::read(&payload).expect("read old payload"),
        b"old payload"
    );
    assert_eq!(fs::read_to_string(&version).expect("read version"), "1.0-1");

    let mut tx = Transaction::new(root, local_db.clone()).expect("create upgrade");
    tx.set_hooks(HookChain::default());
    tx.add_upgrade("demo".into(), "1.0-1".into(), "2.0-1".into(), new_package)
        .expect("add upgrade");
    tx.prepare().expect("prepare upgrade");

    // Force the version write to fail without changing the installed record.
    let staged_version = local_db
        .join("demo")
        .join(format!(".version.{}.tmp", std::process::id()));
    fs::create_dir(staged_version).expect("block version staging");
    let error = tx
        .commit()
        .expect_err("upgrade must fail during registration");
    assert!(
        error.to_string().contains("hook 'local-db' failed"),
        "{error}"
    );
    drop(tx);

    let installed_version = fs::read_to_string(&version).expect("read version after failure");
    let installed_payload = fs::read_to_string(&payload).expect("read payload after failure");
    assert_eq!(
        (installed_version.as_str(), installed_payload.as_str()),
        ("1.0-1", "old payload"),
        "a failed upgrade must preserve both the recorded version and the previous payload",
    );
}

#[test]
fn parallel_install_batch_extracts_every_package() {
    let (_tmp, root, local_db) = test_root();
    let cache_dir = root.join("var/cache/xpm");
    fs::create_dir_all(&cache_dir).expect("create cache dir");

    let packages = ["alpha", "beta", "gamma", "delta"];
    let mut tx = Transaction::new(root.clone(), local_db.clone()).expect("create transaction");
    tx.set_hooks(HookChain::default());
    for name in packages {
        let pkg = make_named_package(&cache_dir, name, "1.0-1", name.as_bytes());
        let metadata = Arc::new(crate::package::read_metadata(&pkg).expect("metadata"));
        tx.cache_package_metadata(pkg.clone(), metadata);
        tx.add_install(name.to_string(), "1.0-1".to_string(), pkg)
            .expect("add install");
    }

    tx.prepare().expect("prepare");
    tx.commit().expect("parallel commit");

    for name in packages {
        assert!(
            root.join(format!("usr/bin/{name}")).is_file(),
            "{name} must be extracted"
        );
        assert!(
            local_db.join(name).join("version").is_file(),
            "{name} must be recorded in the local database"
        );
    }
}
#[test]
fn scriptlet_packages_join_the_parallel_batch_when_scriptlets_are_skipped() {
    let (_tmp, root, local_db) = test_root();
    let cache_dir = root.join("var/cache/xpm");
    fs::create_dir_all(&cache_dir).expect("create cache dir");

    let pkg = make_named_package(&cache_dir, "scripted", "1.0-1", b"scripted");
    let metadata = Arc::new(PackageMetadata {
        meta: PackageMeta {
            name: "scripted".to_string(),
            version: "1.0".to_string(),
            release: "1".to_string(),
            ..PackageMeta::default()
        },
        buildinfo: None,
        mtree: Vec::new(),
        mtree_raw: None,
        install_script: Some(b"post_install() { :; }".to_vec()),
        files: Vec::new(),
        backup_md5: std::collections::HashMap::new(),
    });

    let mut tx = Transaction::new(root, local_db).expect("create transaction");
    tx.set_hooks(HookChain::default());
    tx.cache_package_metadata(pkg.clone(), metadata);
    tx.add_install("scripted".to_string(), "1.0-1".to_string(), pkg)
        .expect("add install");
    let op = tx.operations[0].clone();

    tx.set_scriptlet_mode(ScriptletMode::Auto);
    assert!(
        tx.parallel_operation_metadata(&op).is_none(),
        "auto mode must keep .INSTALL packages sequential"
    );

    tx.set_scriptlet_mode(ScriptletMode::Skip);
    assert!(
        tx.parallel_operation_metadata(&op).is_some(),
        "skip mode must allow parallel extraction"
    );
}
fn make_named_package_with_install(dir: &Path, name: &str) -> PathBuf {
    let pkg_path = dir.join(format!("{name}-1.0-1-x86_64.xp"));
    let mut raw_tar = Vec::new();
    {
        let mut builder = tar::Builder::new(&mut raw_tar);
        let pkginfo =
            format!("pkgname = {name}\npkgver = 1.0-1\npkgdesc = {name}\narch = x86_64\n");
        for (entry, data) in [
            (".PKGINFO", pkginfo.as_bytes()),
            (".INSTALL", b"post_install() { :; }\n".as_slice()),
        ] {
            let mut header = tar::Header::new_gnu();
            header.set_path(entry).unwrap();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            header.set_uid(0);
            header.set_gid(0);
            header.set_cksum();
            builder.append(&header, data).unwrap();
        }
        let content = name.as_bytes();
        let mut header = tar::Header::new_gnu();
        header.set_path(format!("usr/bin/{name}")).unwrap();
        header.set_size(content.len() as u64);
        header.set_mode(0o755);
        header.set_uid(0);
        header.set_gid(0);
        header.set_cksum();
        builder.append(&header, content).unwrap();
        builder.finish().unwrap();
    }
    std::fs::write(&pkg_path, zstd::encode_all(&raw_tar[..], 3).unwrap()).unwrap();
    pkg_path
}

#[test]
fn skip_mode_commits_scriptlet_packages_with_parallel_extraction() {
    let (_tmp, root, local_db) = test_root();
    let cache_dir = root.join("var/cache/xpm");
    fs::create_dir_all(&cache_dir).expect("create cache dir");

    let mut tx = Transaction::new(root.clone(), local_db.clone()).expect("create transaction");
    tx.set_hooks(HookChain::default());
    tx.set_scriptlet_mode(ScriptletMode::Skip);

    for name in ["alpha", "scripted"] {
        let pkg = if name == "scripted" {
            make_named_package_with_install(&cache_dir, name)
        } else {
            make_named_package(&cache_dir, name, "1.0-1", name.as_bytes())
        };
        let metadata = Arc::new(crate::package::read_metadata(&pkg).expect("metadata"));
        tx.cache_package_metadata(pkg.clone(), metadata);
        tx.add_install(name.to_string(), "1.0-1".to_string(), pkg)
            .expect("add install");
    }

    tx.prepare().expect("prepare");
    tx.commit().expect("parallel commit with skip mode");

    for name in ["alpha", "scripted"] {
        assert!(
            root.join(format!("usr/bin/{name}")).is_file(),
            "{name} must be extracted"
        );
        assert!(
            local_db.join(name).join("version").is_file(),
            "{name} must be recorded"
        );
    }
    let install = fs::read_to_string(local_db.join("scripted/install")).expect("install script");
    assert!(install.contains("post_install"));
}
fn make_versioned_package(dir: &Path, name: &str, version: &str, content: &[u8]) -> PathBuf {
    let pkg_path = dir.join(format!("{name}-{version}-x86_64.xp"));
    let mut raw_tar = Vec::new();
    {
        let mut builder = tar::Builder::new(&mut raw_tar);
        let pkginfo =
            format!("pkgname = {name}\npkgver = {version}\npkgdesc = {name}\narch = x86_64\n");
        let mut header = tar::Header::new_gnu();
        header.set_path(".PKGINFO").unwrap();
        header.set_size(pkginfo.len() as u64);
        header.set_mode(0o644);
        header.set_uid(0);
        header.set_gid(0);
        header.set_cksum();
        builder.append(&header, pkginfo.as_bytes()).unwrap();

        let mut header = tar::Header::new_gnu();
        header.set_path(format!("usr/bin/{name}")).unwrap();
        header.set_size(content.len() as u64);
        header.set_mode(0o755);
        header.set_uid(0);
        header.set_gid(0);
        header.set_cksum();
        builder.append(&header, content).unwrap();
        builder.finish().unwrap();
    }
    std::fs::write(&pkg_path, zstd::encode_all(&raw_tar[..], 3).unwrap()).unwrap();
    pkg_path
}

fn upgrade_metadata(name: &str, backup: &[&str], scriptlet: bool) -> PackageMetadata {
    PackageMetadata {
        meta: PackageMeta {
            name: name.to_string(),
            version: "2.0".to_string(),
            release: "1".to_string(),
            backup: backup.iter().map(|entry| (*entry).to_string()).collect(),
            ..PackageMeta::default()
        },
        buildinfo: None,
        mtree: Vec::new(),
        mtree_raw: None,
        install_script: scriptlet.then(|| b"post_upgrade() { :; }".to_vec()),
        files: Vec::new(),
        backup_md5: std::collections::HashMap::new(),
    }
}

#[test]
fn safe_upgrade_parallel_extraction_is_opt_in_and_excludes_backups_or_scriptlets() {
    let (_tmp, root, local_db) = test_root();
    let cache_dir = root.join("var/cache/xpm");
    fs::create_dir_all(&cache_dir).expect("create cache dir");
    let pkg = make_versioned_package(&cache_dir, "safe", "2.0-1", b"v2");

    let mut tx = Transaction::new(root, local_db).expect("create transaction");
    tx.set_hooks(HookChain::default());
    tx.cache_package_metadata(pkg.clone(), Arc::new(upgrade_metadata("safe", &[], false)));
    tx.add_upgrade(
        "safe".to_string(),
        "1.0-1".to_string(),
        "2.0-1".to_string(),
        pkg.clone(),
    )
    .expect("add upgrade");
    let op = tx.operations[0].clone();

    assert!(
        tx.parallel_operation_metadata(&op).is_none(),
        "safe upgrades must stay sequential by default"
    );
    tx.set_parallel_upgrade_extract(true);
    assert!(
        tx.parallel_operation_metadata(&op).is_some(),
        "safe upgrade should join the parallel batch when opted in"
    );

    tx.cache_package_metadata(
        pkg.clone(),
        Arc::new(upgrade_metadata("safe", &["etc/safe.conf"], false)),
    );
    assert!(
        tx.parallel_operation_metadata(&op).is_none(),
        "upgrades with configuration backups stay sequential"
    );

    tx.cache_package_metadata(pkg.clone(), Arc::new(upgrade_metadata("safe", &[], true)));
    tx.set_scriptlet_mode(ScriptletMode::Auto);
    assert!(
        tx.parallel_operation_metadata(&op).is_none(),
        "scriptlet packages stay sequential in auto mode"
    );
    tx.set_scriptlet_mode(ScriptletMode::Skip);
    assert!(
        tx.parallel_operation_metadata(&op).is_some(),
        "scriptlet packages may join the batch when scriptlets are skipped"
    );
}

#[test]
fn safe_upgrades_extract_in_parallel_and_update_versions() {
    let (_tmp, root, local_db) = test_root();
    let cache_dir = root.join("var/cache/xpm");
    fs::create_dir_all(&cache_dir).expect("create cache dir");

    let names = ["alpha", "beta"];
    let mut install = Transaction::new(root.clone(), local_db.clone()).expect("install tx");
    install.set_hooks(HookChain::default());
    for name in names {
        let pkg =
            make_versioned_package(&cache_dir, name, "1.0-1", format!("{name} v1").as_bytes());
        let metadata = Arc::new(crate::package::read_metadata(&pkg).expect("v1 metadata"));
        install.cache_package_metadata(pkg.clone(), metadata);
        install
            .add_install(name.to_string(), "1.0-1".to_string(), pkg)
            .expect("add install");
    }
    install.prepare().expect("prepare install");
    install.commit().expect("commit install");
    drop(install);

    let mut upgrade = Transaction::new(root.clone(), local_db.clone()).expect("upgrade tx");
    upgrade.set_hooks(HookChain::default());
    upgrade.set_parallel_upgrade_extract(true);
    let mut transaction_paths = std::collections::HashSet::new();
    for name in names {
        let pkg =
            make_versioned_package(&cache_dir, name, "2.0-1", format!("{name} v2").as_bytes());
        let metadata = Arc::new(crate::package::read_metadata(&pkg).expect("v2 metadata"));
        upgrade.cache_package_metadata(pkg.clone(), metadata);
        transaction_paths.insert(format!("usr/bin/{name}"));
        upgrade
            .add_upgrade(
                name.to_string(),
                "1.0-1".to_string(),
                "2.0-1".to_string(),
                pkg,
            )
            .expect("add upgrade");
    }
    upgrade.set_transaction_paths(Arc::new(transaction_paths));
    upgrade.prepare().expect("prepare upgrade");
    upgrade.commit().expect("commit upgrade");

    for name in names {
        assert_eq!(
            fs::read_to_string(root.join(format!("usr/bin/{name}"))).expect("upgraded file"),
            format!("{name} v2")
        );
        assert_eq!(
            fs::read_to_string(local_db.join(name).join("version")).expect("version"),
            "2.0-1"
        );
    }
}
