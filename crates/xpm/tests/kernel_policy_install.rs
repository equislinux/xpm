//! Kernel policy enforcement in `xpm install --print`.
//!
//! The fixture writes a sync database directly, so the test is hermetic and
//! never touches the network or the host policy files.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const POLICY: &str = r#"
schema = 1
name = "kavrion-kernel-policy"
version = "test"

[defaults]
profile = "kavrion"
require_policy = true

[kernel]
provider = "kavrion-kernel"
provider_provides = ["linux"]

[profiles.kavrion]
arch_repositories = false

[profiles.arch-compat]
arch_repositories = true
linux_headers = "deny-unless-forced"

[[rules]]
id = "block-arch-kernels"
action = "block"
reason = "Kavrion uses kavrion-kernel"
packages = ["linux", "linux-zen"]
patterns = ["linux-*"]
exceptions = ["linux-firmware", "linux-firmware-*", "linux-api-headers"]

[[rules]]
id = "require-kernel-provider"
action = "require"
reason = "this package set needs a kernel provider"
depends = ["linux"]
provider = "kavrion-kernel"

[[rules]]
id = "deny-bad"
action = "deny"
reason = "never allowed"
packages = ["bad-pkg"]
"#;

struct Package<'a> {
    name: &'a str,
    version: &'a str,
    depends: &'a [&'a str],
    provides: &'a [&'a str],
}

fn packages() -> Vec<Package<'static>> {
    vec![
        Package {
            name: "linux",
            version: "7.3.8-1",
            depends: &[],
            provides: &[],
        },
        Package {
            name: "kavrion-kernel",
            version: "1.0-1",
            depends: &[],
            provides: &["linux"],
        },
        Package {
            name: "needs-linux",
            version: "1.0-1",
            depends: &["linux"],
            provides: &[],
        },
        Package {
            name: "linux-firmware",
            version: "20260101-1",
            depends: &[],
            provides: &[],
        },
        Package {
            name: "bad-pkg",
            version: "1.0-1",
            depends: &[],
            provides: &[],
        },
        Package {
            name: "needs-linux-versioned",
            version: "1.0-1",
            depends: &["linux>=6.0"],
            provides: &[],
        },
    ]
}

/// Builds an xpkg-extended repo database (a gzip tarball with one `desc`
/// entry per package).
fn build_db(packages: &[Package<'_>]) -> Vec<u8> {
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
            .expect("append db entry");
    }

    let gz = builder.into_inner().expect("finish tar");
    gz.finish().expect("finish gzip")
}

struct Fixture {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    config: PathBuf,
    policy: PathBuf,
    policy_dir: PathBuf,
    home: PathBuf,
    hooks: PathBuf,
    alpm_hooks: PathBuf,
}

impl Fixture {
    fn new(policy_text: &str, packages: &[Package<'_>]) -> Self {
        let tmp = tempfile::TempDir::new().expect("tmp");
        let root = tmp.path().join("root");
        let db_path = root.join("var/lib/xpm");
        let sync_dir = db_path.join("sync");
        let home = tmp.path().join("home");
        let hooks = tmp.path().join("hooks");
        let alpm_hooks = tmp.path().join("alpm-hooks");
        let policy_dir = tmp.path().join("policy.d");
        for dir in [&sync_dir, &home, &policy_dir] {
            fs::create_dir_all(dir).expect("dir");
        }

        fs::write(sync_dir.join("test.db"), build_db(packages)).expect("sync db");

        let policy = tmp.path().join("policy.toml");
        fs::write(&policy, policy_text).expect("policy");

        let config = tmp.path().join("xpm.conf");
        fs::write(
            &config,
            format!(
                "[options]\nroot_dir = \"{}\"\ndb_path = \"{}\"\ncache_dir = \"{}\"\n\
                 sig_level = \"never\"\ndatabase_sig_level = \"never\"\ncolor = false\n\
                 alpm_hooks = false\nshell_integration = false\nscriptlet_mode = \"skip\"\n\
                 check_space = false\n\n\
                 [[repo]]\nname = \"test\"\nserver = [\"http://127.0.0.1:1/test\"]\nsig_level = \"never\"\n",
                root.display(),
                db_path.display(),
                root.join("var/cache/xpm/pkg").display(),
            ),
        )
        .expect("config");

        Self {
            _tmp: tmp,
            root,
            config,
            policy,
            policy_dir,
            home,
            hooks,
            alpm_hooks,
        }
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

    fn run_with(&self, args: &[&str], envs: &[(&str, &str)]) -> Output {
        let mut command = self.command(args);
        command
            .env_remove("XPM_KERNEL_POLICY")
            .env_remove("XPM_KERNEL_POLICY_DIR")
            .env_remove("XPM_KAVRION_PROFILE")
            .env_remove("XPM_KAVRION");
        for (key, value) in envs {
            command.env(key, value);
        }
        command.output().expect("run xpm")
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn install_print_applies_policy_filtering_and_force() {
    let fixture = Fixture::new(POLICY, &packages());

    // A dependency on `linux` is satisfied by the provider, never by the
    // blocked Arch kernel that the resolver would otherwise prefer.
    let needs = fixture.run(&["install", "--print", "needs-linux"]);
    let out = stdout(&needs);
    assert!(
        needs.status.success(),
        "needs-linux must resolve: {}",
        stderr(&needs)
    );
    assert!(out.contains("Kernel policy: profile kavrion"), "{out}");
    assert!(
        out.lines().any(|line| line == "kavrion-kernel 1.0-1"),
        "provider must be in the plan: {out}"
    );
    assert!(
        !out.lines().any(|line| line == "linux 7.3.8-1"),
        "blocked linux must not enter the plan: {out}"
    );

    // Explicit requests are checked before resolution.
    let blocked = fixture.run(&["install", "--print", "linux"]);
    let err = stderr(&blocked);
    assert!(!blocked.status.success(), "linux must be rejected");
    assert!(err.contains("blocked by policy"), "{err}");
    assert!(err.contains("--force"), "{err}");

    // --force overrides the block and warns exactly once (the explicit check
    // and the plan check must not duplicate the same warning).
    let forced = fixture.run(&["install", "--print", "linux", "--force"]);
    let out = stdout(&forced);
    assert!(
        forced.status.success(),
        "linux --force must resolve: {}",
        stderr(&forced)
    );
    assert!(
        out.lines().any(|line| line == "linux 7.3.8-1"),
        "forced linux must be in the plan: {out}"
    );
    assert_eq!(
        out.matches("overridden by --force").count(),
        1,
        "warning must be emitted once: {out}"
    );

    // deny is absolute: --force cannot bypass it.
    let denied = fixture.run(&["install", "--print", "--force", "bad-pkg"]);
    assert!(!denied.status.success(), "deny must reject bad-pkg");
    assert!(
        stderr(&denied).contains("denied by policy"),
        "{}",
        stderr(&denied)
    );

    // Policy exceptions stay installable without --force.
    let firmware = fixture.run(&["install", "--print", "linux-firmware"]);
    assert!(
        firmware.status.success(),
        "linux-firmware must be allowed: {}",
        stderr(&firmware)
    );
}

#[test]
fn versioned_linux_requests_and_dependencies_get_specific_diagnostics() {
    let fixture = Fixture::new(POLICY, &packages());

    // Explicit versioned request: the provider only supplies an unversioned
    // `linux`, so explain the two supported escapes before the solver runs.
    let explicit = fixture.run(&["install", "--print", "linux>=6.0"]);
    assert!(!explicit.status.success());
    let error = stderr(&explicit);
    assert!(error.contains("linux>=6.0"), "{error}");
    assert!(error.contains("kavrion-kernel"), "{error}");
    assert!(error.contains("without a version"), "{error}");
    assert!(
        error.contains("--assume-installed linux=<version>"),
        "{error}"
    );
    assert!(error.contains("--force"), "{error}");

    // --assume-installed satisfies the constraint without installing Linux.
    let assumed = fixture.run(&[
        "install",
        "--print",
        "linux>=6.0",
        "--assume-installed",
        "linux=6.12.1",
    ]);
    assert!(
        assumed.status.success(),
        "assumed linux must satisfy the request: {}",
        stderr(&assumed)
    );
    let out = stdout(&assumed);
    assert!(
        !out.lines().any(|line| line == "linux 7.3.8-1"),
        "assumed linux must not install the Arch package: {out}"
    );

    // Direct versioned dependency of an explicit package names the package.
    let direct = fixture.run(&["install", "--print", "needs-linux-versioned"]);
    assert!(!direct.status.success());
    let error = stderr(&direct);
    assert!(error.contains("needs-linux-versioned"), "{error}");
    assert!(error.contains("linux>=6.0"), "{error}");
    assert!(error.contains("--assume-installed"), "{error}");

    let direct_assumed = fixture.run(&[
        "install",
        "--print",
        "needs-linux-versioned",
        "--assume-installed",
        "linux=6.12.1",
    ]);
    assert!(
        direct_assumed.status.success(),
        "assumed linux must satisfy the dependency: {}",
        stderr(&direct_assumed)
    );
    let out = stdout(&direct_assumed);
    assert!(
        out.lines()
            .any(|line| line == "needs-linux-versioned 1.0-1"),
        "{out}"
    );
    assert!(!out.lines().any(|line| line == "linux 7.3.8-1"), "{out}");

    // --force keeps the documented escape hatch to a real Arch kernel.
    let forced = fixture.run(&["install", "--print", "needs-linux-versioned", "--force"]);
    assert!(
        forced.status.success(),
        "--force must resolve the dependency against linux: {}",
        stderr(&forced)
    );
    let out = stdout(&forced);
    assert!(out.lines().any(|line| line == "linux 7.3.8-1"), "{out}");
}

#[test]
fn unsupported_schema_fails_closed() {
    let schema_two = POLICY.replace("schema = 1", "schema = 2");
    let fixture = Fixture::new(&schema_two, &packages());

    let output = fixture.run(&["install", "--print", "needs-linux"]);
    assert!(!output.status.success(), "schema 2 must fail closed");
    let err = stderr(&output);
    assert!(
        err.contains("unsupported policy schema 2"),
        "error must name the schema: {err}"
    );
}

#[test]
fn disabled_mode_keeps_generic_install_behavior() {
    let fixture = Fixture::new(POLICY, &packages());

    // No Kavrion env vars and no root profile/policy: `linux` is a normal
    // package and no policy message is printed.
    let generic = fixture.run_generic(&["install", "--print", "linux"]);
    let out = stdout(&generic);
    assert!(
        generic.status.success(),
        "linux must resolve without Kavrion: {}",
        stderr(&generic)
    );
    assert!(
        out.lines().any(|line| line == "linux 7.3.8-1"),
        "generic mode must keep linux: {out}"
    );
    assert!(!out.contains("Kernel policy"), "{out}");
    assert!(!stderr(&generic).contains("blocked by policy"));

    // XPM_KAVRION=0 wins even when an explicit policy is configured.
    let policy = fixture.policy.to_str().expect("policy path");
    let policy_dir = fixture.policy_dir.to_str().expect("policy dir");
    let forced_off = fixture.run_with(
        &["install", "--print", "linux", "--force"],
        &[
            ("XPM_KERNEL_POLICY", policy),
            ("XPM_KERNEL_POLICY_DIR", policy_dir),
            ("XPM_KAVRION_PROFILE", "kavrion"),
            ("XPM_KAVRION", "0"),
        ],
    );
    let out = stdout(&forced_off);
    assert!(
        forced_off.status.success(),
        "forced-off must behave generically: {}",
        stderr(&forced_off)
    );
    assert!(out.lines().any(|line| line == "linux 7.3.8-1"), "{out}");
    assert!(!out.contains("Kernel policy"), "{out}");
    assert!(!out.contains("overridden by --force"), "{out}");
}

#[test]
fn forced_mode_applies_the_builtin_floor_without_policy_files() {
    let fixture = Fixture::new(POLICY, &packages());

    let blocked = fixture.run_with(&["install", "--print", "linux"], &[("XPM_KAVRION", "1")]);
    assert!(
        !blocked.status.success(),
        "XPM_KAVRION=1 must apply the built-in floor"
    );
    let err = stderr(&blocked);
    assert!(err.contains("blocked by policy"), "{err}");
    assert!(err.contains("kavrion-kernel"), "{err}");

    let forced = fixture.run_with(
        &["install", "--print", "linux", "--force"],
        &[("XPM_KAVRION", "1")],
    );
    assert!(
        forced.status.success(),
        "--force must override the built-in floor: {}",
        stderr(&forced)
    );
    let out = stdout(&forced);
    assert!(out.lines().any(|line| line == "linux 7.3.8-1"), "{out}");
    assert!(out.contains("overridden by --force"), "{out}");
}

#[test]
fn root_profile_file_enables_kavrion_for_that_root() {
    let fixture = Fixture::new(POLICY, &packages());
    let profile_dir = fixture.root.join("etc/kavrion");
    fs::create_dir_all(&profile_dir).expect("profile dir");
    fs::write(profile_dir.join("profile"), "kavrion\n").expect("profile");

    let blocked = fixture.run_generic(&["install", "--print", "linux"]);
    assert!(
        !blocked.status.success(),
        "root profile must enable the built-in floor: {}",
        stderr(&blocked)
    );
    assert!(stderr(&blocked).contains("blocked by policy"));

    // The host `/etc/kavrion/profile`, if any, is irrelevant for this root.
    let other = Fixture::new(POLICY, &packages());
    let generic = other.run_generic(&["install", "--print", "linux"]);
    assert!(
        generic.status.success(),
        "a different root without a profile must stay generic: {}",
        stderr(&generic)
    );
}
