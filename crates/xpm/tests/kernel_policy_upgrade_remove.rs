//! Policy enforcement for `remove` and `upgrade`, including `--force`
//! journaling.
//!
//! Upgrade planning is exercised with `--print`, so the test only needs a
//! tiny HTTP server for the sync database; no package archives are downloaded.

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};
use std::thread;

use xpm_core::journal::Journal;

// ── Minimal HTTP server ─────────────────────────────────────────────────────

struct TestServer {
    base_url: String,
    routes: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

impl TestServer {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let routes: Arc<Mutex<HashMap<String, Vec<u8>>>> = Arc::new(Mutex::new(HashMap::new()));
        let served = Arc::clone(&routes);

        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut buffer = [0u8; 8192];
                let read = stream.read(&mut buffer).unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..read]);
                let path = request
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("/")
                    .to_string();

                let body = served.lock().expect("routes").get(&path).cloned();
                let response = match body {
                    Some(body) => {
                        let mut response = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        )
                        .into_bytes();
                        response.extend_from_slice(&body);
                        response
                    }
                    None => {
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                            .to_vec()
                    }
                };
                let _ = stream.write_all(&response);
            }
        });

        Self {
            base_url: format!("http://127.0.0.1:{port}"),
            routes,
        }
    }

    fn set(&self, path: &str, bytes: Vec<u8>) {
        self.routes
            .lock()
            .expect("routes")
            .insert(path.to_string(), bytes);
    }
}

// ── Repository fixture ─────────────────────────────────────────────────────

struct DbPackage<'a> {
    name: &'a str,
    version: &'a str,
    depends: &'a [&'a str],
    provides: &'a [&'a str],
}

fn build_db(packages: &[DbPackage<'_>]) -> Vec<u8> {
    let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let mut builder = tar::Builder::new(gz);

    for package in packages {
        let mut desc = format!(
            "%NAME%\n{}\n\n%VERSION%\n{}\n\n%ARCH%\n{}\n\n%FILENAME%\n{}-{}-{}.xp\n",
            package.name,
            package.version,
            std::env::consts::ARCH,
            package.name,
            package.version,
            std::env::consts::ARCH,
        );
        if !package.depends.is_empty() {
            desc.push_str("\n%DEPENDS%\n");
            for depend in package.depends {
                desc.push_str(depend);
                desc.push('\n');
            }
        }
        if !package.provides.is_empty() {
            desc.push_str("\n%PROVIDES%\n");
            for provide in package.provides {
                desc.push_str(provide);
                desc.push('\n');
            }
        }

        let mut header = tar::Header::new_gnu();
        header.set_size(desc.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder
            .append_data(
                &mut header,
                format!("{}-{}/desc", package.name, package.version),
                desc.as_bytes(),
            )
            .expect("db entry");
    }

    let gz = builder.into_inner().expect("finish tar");
    gz.finish().expect("finish gzip")
}

const POLICY: &str = r#"
schema = 1
name = "kavrion-kernel-policy"
version = "test"

[defaults]
profile = "kavrion"

[kernel]
provider = "kavrion-kernel"
provider_provides = ["linux"]

[profiles.kavrion]
arch_repositories = false

[profiles.arch-compat]
arch_repositories = true

[[rules]]
id = "block-arch-kernels"
action = "block"
reason = "Kavrion uses kavrion-kernel"
packages = ["linux"]

[[rules]]
id = "protect-kavrion-core"
action = "protect"
reason = "Kavrion core packages cannot be removed without --force"
packages = ["kavrion-kernel", "kavrion-kernel-policy"]

[[rules]]
id = "deny-bad"
action = "deny"
reason = "never allowed"
packages = ["bad-pkg"]
"#;

struct Fixture {
    _tmp: tempfile::TempDir,
    db_path: PathBuf,
    config: PathBuf,
    policy: PathBuf,
    policy_dir: PathBuf,
    home: PathBuf,
    hooks: PathBuf,
    alpm_hooks: PathBuf,
}

impl Fixture {
    fn new(server_base: &str) -> Self {
        let tmp = tempfile::TempDir::new().expect("tmp");
        let root = tmp.path().join("root");
        let db_path = root.join("var/lib/xpm");
        let home = tmp.path().join("home");
        let policy_dir = tmp.path().join("policy.d");
        fs::create_dir_all(&db_path).expect("db dir");
        fs::create_dir_all(&home).expect("home");
        fs::create_dir_all(&policy_dir).expect("policy dir");
        fs::create_dir_all(root.join("var/cache/xpm/pkg")).expect("cache");

        let config = tmp.path().join("xpm.conf");
        fs::write(
            &config,
            format!(
                "[options]\nroot_dir = \"{}\"\ndb_path = \"{}\"\ncache_dir = \"{}\"\n\
                 sig_level = \"never\"\ndatabase_sig_level = \"never\"\ncolor = false\n\
                 parallel_downloads = 1\ncheck_space = false\nalpm_hooks = false\n\
                 scriptlet_mode = \"skip\"\n\n\
                 [[repo]]\nname = \"test\"\nserver = [\"{server_base}/x/$arch\"]\n\
                 sig_level = \"never\"\ndatabase_sig_level = \"never\"\n",
                root.display(),
                db_path.display(),
                root.join("var/cache/xpm/pkg").display(),
            ),
        )
        .expect("config");

        let policy = tmp.path().join("policy.toml");
        fs::write(&policy, POLICY).expect("policy");
        let hooks = tmp.path().join("hooks");
        let alpm_hooks = tmp.path().join("alpm-hooks");

        Self {
            _tmp: tmp,
            db_path,
            config,
            policy,
            policy_dir,
            home,
            hooks,
            alpm_hooks,
        }
    }

    fn local_db(&self) -> PathBuf {
        self.db_path.join("local")
    }

    fn install_into_db(&self, name: &str, version: &str, provides: &[&str]) {
        let dir = self.local_db().join(name);
        fs::create_dir_all(&dir).expect("package db dir");
        fs::write(dir.join("version"), version).expect("version");
        fs::write(dir.join("depends"), "").expect("depends");
        fs::write(dir.join("provides"), provides.join("\n")).expect("provides");
        fs::write(dir.join("reason"), "explicit").expect("reason");
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_xpm"));
        command
            .arg("-c")
            .arg(&self.config)
            .arg("--no-confirm")
            .args(args)
            .env("HOME", &self.home)
            .env("XPM_HOOKS_DIR", &self.hooks)
            .env("XPM_ALPM_HOOKS_DIRS", &self.alpm_hooks);
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args)
            .env("XPM_KERNEL_POLICY", &self.policy)
            .env("XPM_KERNEL_POLICY_DIR", &self.policy_dir)
            .env("XPM_KAVRION_PROFILE", "kavrion")
            .output()
            .expect("run xpm")
    }

    /// Generic upstream environment: no Kavrion env vars and no root files.
    fn run_generic(&self, args: &[&str]) -> Output {
        self.command(args)
            .env_remove("XPM_KERNEL_POLICY")
            .env_remove("XPM_KERNEL_POLICY_DIR")
            .env_remove("XPM_KAVRION_PROFILE")
            .env_remove("XPM_KAVRION")
            .output()
            .expect("run xpm")
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn remove_protected_requires_force_and_journals_force() {
    let fixture = Fixture::new("http://127.0.0.1:1");
    fixture.install_into_db("kavrion-kernel", "1.0-1", &["linux"]);

    let blocked = fixture.run(&["remove", "kavrion-kernel"]);
    let err = stderr(&blocked);
    assert!(!blocked.status.success(), "protected remove must fail");
    assert!(err.contains("protected by policy"), "{err}");
    assert!(err.contains("--force"), "{err}");
    assert!(
        fixture
            .local_db()
            .join("kavrion-kernel")
            .join("version")
            .exists(),
        "blocked removal must not touch the local database"
    );

    let forced = fixture.run(&["remove", "--force", "kavrion-kernel"]);
    let out = stdout(&forced);
    assert!(
        forced.status.success(),
        "remove --force failed: {}",
        stderr(&forced)
    );
    assert!(
        out.contains(":: policy: --force recorded in the journal"),
        "{out}"
    );
    assert!(
        !fixture.local_db().join("kavrion-kernel").exists(),
        "forced removal must delete the local database entry"
    );

    let journals = Journal::list(&fixture.db_path.join("journal")).expect("journals");
    let journal = journals
        .iter()
        .find(|journal| journal.action == "remove" && journal.result == "ok")
        .expect("remove journal");
    assert_eq!(journal.forced.len(), 1, "{:?}", journal.forced);
    assert_eq!(journal.forced[0].package, "kavrion-kernel");
    assert_eq!(journal.forced[0].operation, "remove");
    assert_eq!(journal.forced[0].reason, "policy --force");
    assert!(journal.to_json().contains("\"policy --force\""));
}

#[test]
fn remove_deny_is_never_overridden_by_force() {
    let fixture = Fixture::new("http://127.0.0.1:1");
    fixture.install_into_db("bad-pkg", "1.0-1", &[]);

    let denied = fixture.run(&["remove", "--force", "bad-pkg"]);
    assert!(!denied.status.success(), "deny must block removal");
    let err = stderr(&denied);
    assert!(err.contains("denied by policy"), "{err}");
}

#[test]
fn upgrade_linux_is_blocked_unless_force() {
    let server = TestServer::start();
    let fixture = Fixture::new(&server.base_url);
    server.set(
        &format!("/x/{}/test.db", std::env::consts::ARCH),
        build_db(&[DbPackage {
            name: "linux",
            version: "7.4.0-1",
            depends: &[],
            provides: &[],
        }]),
    );
    fixture.install_into_db("linux", "7.3.8-1", &[]);

    let blocked = fixture.run(&["upgrade", "--print"]);
    let err = stderr(&blocked);
    assert!(!blocked.status.success(), "linux upgrade must be blocked");
    assert!(err.contains("blocked by policy"), "{err}");
    assert!(err.contains("--force"), "{err}");

    let forced = fixture.run(&["upgrade", "--print", "--force"]);
    let out = stdout(&forced);
    assert!(
        forced.status.success(),
        "linux upgrade --force failed: {}",
        stderr(&forced)
    );
    assert!(
        out.contains("block-arch-kernels overridden by --force"),
        "{out}"
    );
    assert!(
        out.contains("linux 7.3.8-1 -> 7.4.0-1"),
        "forced upgrade must plan linux: {out}"
    );
}

#[test]
fn upgrade_kavrion_kernel_stays_allowed() {
    let server = TestServer::start();
    let fixture = Fixture::new(&server.base_url);
    server.set(
        &format!("/x/{}/test.db", std::env::consts::ARCH),
        build_db(&[DbPackage {
            name: "kavrion-kernel",
            version: "2.0-1",
            depends: &[],
            provides: &["linux"],
        }]),
    );
    fixture.install_into_db("kavrion-kernel", "1.0-1", &["linux"]);

    let upgrade = fixture.run(&["upgrade", "--print"]);
    let out = stdout(&upgrade);
    assert!(
        upgrade.status.success(),
        "kavrion-kernel upgrade failed: {}",
        stderr(&upgrade)
    );
    assert!(
        out.contains("kavrion-kernel 1.0-1 -> 2.0-1"),
        "allowed upgrade must be planned: {out}"
    );
    assert!(!out.contains("protected by policy"), "{out}");
}

#[test]
fn disabled_mode_upgrades_and_removes_without_policy() {
    let server = TestServer::start();
    let fixture = Fixture::new(&server.base_url);
    server.set(
        &format!("/x/{}/test.db", std::env::consts::ARCH),
        build_db(&[DbPackage {
            name: "linux",
            version: "7.4.0-1",
            depends: &[],
            provides: &[],
        }]),
    );
    fixture.install_into_db("linux", "7.3.8-1", &[]);

    let upgrade = fixture.run_generic(&["upgrade", "--print"]);
    let out = stdout(&upgrade);
    assert!(
        upgrade.status.success(),
        "generic upgrade failed: {}",
        stderr(&upgrade)
    );
    assert!(
        out.contains("linux 7.3.8-1 -> 7.4.0-1"),
        "generic upgrade must keep linux: {out}"
    );
    assert!(!out.contains("Kernel policy"), "{out}");
    assert!(!out.contains(":: policy:"), "{out}");

    fixture.install_into_db("kavrion-kernel", "1.0-1", &["linux"]);
    let remove = fixture.run_generic(&["remove", "--force", "kavrion-kernel"]);
    assert!(
        remove.status.success(),
        "generic remove failed: {}",
        stderr(&remove)
    );
    let out = stdout(&remove);
    assert!(!out.contains("Kernel policy"), "{out}");
    assert!(!out.contains(":: policy:"), "{out}");

    let journals = Journal::list(&fixture.db_path.join("journal")).expect("journals");
    let journal = journals
        .iter()
        .find(|journal| journal.action == "remove" && journal.result == "ok")
        .expect("remove journal");
    assert!(
        journal.forced.is_empty(),
        "generic --force must not journal a policy override: {:?}",
        journal.forced
    );
}
