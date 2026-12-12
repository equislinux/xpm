//! Kernel policy enforcement inside a real transaction: scriptlets, ALPM
//! hooks and post-commit actions.
//!
//! The fixture installs local `.pkg.tar.zst` files against a temporary root,
//! so no network, root privileges or host policy files are required. A fake
//! `x` in a temporary PATH records the `kernel-sync` action.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use sha2::{Digest, Sha256};
use xpm_core::journal::Journal;

fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Builds a minimal installable package with one file and an optional
/// `.INSTALL` scriptlet.
fn build_package(name: &str, version: &str, install_script: Option<&str>) -> Vec<u8> {
    let file = format!("usr/share/{name}/marker");
    let content = format!("{name} {version}\n");
    let pkginfo = format!(
        "pkgname = {name}\npkgver = {version}\narch = {}\n",
        std::env::consts::ARCH
    );
    let mtree = format!(
        "#mtree\n./{file} type=file mode=0755 size={} sha256digest={} uid=0 gid=0\n",
        content.len(),
        sha256_hex(content.as_bytes())
    );

    let mut entries: Vec<(&str, &[u8], u32)> = vec![
        (".PKGINFO", pkginfo.as_bytes(), 0o644),
        (".MTREE", mtree.as_bytes(), 0o644),
    ];
    if let Some(script) = install_script {
        entries.push((".INSTALL", script.as_bytes(), 0o644));
    }
    entries.push((file.as_str(), content.as_bytes(), 0o755));

    let mut raw = Vec::new();
    {
        let mut builder = tar::Builder::new(&mut raw);
        for (path, data, mode) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_path(path).expect("tar path");
            header.set_size(data.len() as u64);
            header.set_mode(mode);
            header.set_cksum();
            builder.append(&header, data).expect("append package entry");
        }
        builder.finish().expect("finish package tar");
    }

    zstd::encode_all(&raw[..], 1).expect("compress package")
}

struct Fixture {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    db_path: PathBuf,
    config: PathBuf,
    policy: PathBuf,
    policy_dir: PathBuf,
    home: PathBuf,
    hooks: PathBuf,
    alpm_hooks: PathBuf,
    bin: PathBuf,
    work: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let tmp = tempfile::TempDir::new().expect("tmp");
        let root = tmp.path().join("root");
        let db_path = root.join("var/lib/xpm");
        let home = tmp.path().join("home");
        let policy_dir = tmp.path().join("policy.d");
        let alpm_hooks = tmp.path().join("alpm-hooks");
        let bin = tmp.path().join("bin");
        let work = tmp.path().join("work");
        for dir in [&db_path, &home, &policy_dir, &alpm_hooks, &bin, &work] {
            fs::create_dir_all(dir).expect("dir");
        }

        let config = tmp.path().join("xpm.conf");
        fs::write(
            &config,
            format!(
                "[options]\nroot_dir = \"{}\"\ndb_path = \"{}\"\ncache_dir = \"{}\"\n\
                 sig_level = \"never\"\ndatabase_sig_level = \"never\"\ncolor = false\n\
                 alpm_hooks = true\nshell_integration = false\nscriptlet_mode = \"auto\"\n\
                 check_space = false\n\n\
                 [[repo]]\nname = \"test\"\nserver = [\"http://127.0.0.1:1/test\"]\nsig_level = \"never\"\n",
                root.display(),
                db_path.display(),
                root.join("var/cache/xpm/pkg").display(),
            ),
        )
        .expect("config");

        let policy = tmp.path().join("policy.toml");
        let hooks = tmp.path().join("hooks");
        Self {
            _tmp: tmp,
            root,
            db_path,
            config,
            policy,
            policy_dir,
            home,
            hooks,
            alpm_hooks,
            bin,
            work,
        }
    }

    fn write_policy(&self, text: &str) {
        fs::write(&self.policy, text).expect("policy");
    }

    fn executable(&self, path: PathBuf, body: &str) -> PathBuf {
        fs::write(&path, body).expect("script");
        let mut perms = fs::metadata(&path).expect("script meta").permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&path, perms).expect("script chmod");
        path
    }

    fn script(&self, name: &str, body: &str) -> PathBuf {
        self.executable(self.work.join(name), body)
    }

    fn bin_script(&self, name: &str, body: &str) -> PathBuf {
        self.executable(self.bin.join(name), body)
    }

    fn hook(&self, name: &str, target: &str, exec: &str) {
        fs::write(
            self.alpm_hooks.join(format!("{name}.hook")),
            format!(
                "[Trigger]\nOperation = Install\nType = Package\nTarget = {target}\n\n\
                 [Action]\nWhen = PostTransaction\nExec = {exec}\n"
            ),
        )
        .expect("hook");
    }

    fn package(&self, name: &str, version: &str, install_script: Option<&str>) -> PathBuf {
        let path = self.work.join(format!(
            "{name}-{version}-{}.pkg.tar.zst",
            std::env::consts::ARCH
        ));
        fs::write(&path, build_package(name, version, install_script)).expect("package");
        path
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut path = self.bin.as_os_str().to_os_string();
        path.push(":");
        path.push(std::env::var_os("PATH").unwrap_or_default());

        let mut command = Command::new(env!("CARGO_BIN_EXE_xpm"));
        command
            .arg("-c")
            .arg(&self.config)
            .arg("--no-confirm")
            .args(args)
            .env("HOME", &self.home)
            .env("PATH", path)
            .env("XPM_HOOKS_DIR", &self.hooks)
            .env("XPM_ALPM_HOOKS_DIRS", &self.alpm_hooks)
            .env("XPM_ALPM_HOOKS_NO_CHROOT", "1");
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

    fn out(&self, name: &str) -> PathBuf {
        self.work.join(name)
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn policy_text(denied_command: &Path) -> String {
    format!(
        r#"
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

[hooks]
deny_targets = ["linux"]
deny_commands = ["/usr/bin/mkinitcpio", "{}"]
skip_scriptlets = ["kavrion-kernel", "kavrion-kernel-policy", "kavrion-module-*"]

[[actions]]
package = "kavrion-kernel"
action = "kernel-sync"
operations = ["install"]

[[actions]]
package = "kavrion-kernel-policy"
action = "policy-reload"
operations = ["install"]

[[actions]]
package = "kavrion-module-demo"
action = "module-index"
operations = ["install"]
"#,
        denied_command.display()
    )
}

#[test]
fn transaction_applies_policy_to_scriptlets_hooks_and_actions() {
    let fixture = Fixture::new();

    let scriptlet_marker = fixture.out("scriptlet-ran");
    let allowed_marker = fixture.out("allowed-hook-ran");
    let denied_target_marker = fixture.out("denied-target-ran");
    let denied_command_marker = fixture.out("denied-command-ran");
    let x_marker = fixture.out("x-ran");

    let allowed_hook = fixture.script(
        "allowed-hook.sh",
        &format!("#!/bin/sh\ntouch '{}'\n", allowed_marker.display()),
    );
    let denied_target_hook = fixture.script(
        "denied-target-hook.sh",
        &format!("#!/bin/sh\ntouch '{}'\n", denied_target_marker.display()),
    );
    let denied_command_hook = fixture.script(
        "denied-command-hook.sh",
        &format!("#!/bin/sh\ntouch '{}'\n", denied_command_marker.display()),
    );
    let _x = fixture.bin_script("x", &format!("#!/bin/sh\ntouch '{}'\n", x_marker.display()));

    fixture.write_policy(&policy_text(&denied_command_hook));

    fixture.hook(
        "10-linux",
        "linux",
        &denied_target_hook.display().to_string(),
    );
    fixture.hook(
        "20-allowed",
        "kavrion-kernel",
        &allowed_hook.display().to_string(),
    );
    fixture.hook(
        "30-denied-command",
        "kavrion-kernel",
        &denied_command_hook.display().to_string(),
    );
    fixture.hook("40-mkinitcpio", "kavrion-kernel", "/usr/bin/mkinitcpio -P");

    let kernel_script = format!(
        "post_install() {{ touch '{}'; }}\n",
        scriptlet_marker.display()
    );
    let kernel = fixture.package("kavrion-kernel", "1.0-1", Some(&kernel_script));
    let linux = fixture.package("linux", "7.3.8-1", None);
    let policy_pkg = fixture.package("kavrion-kernel-policy", "1-1", None);
    let module = fixture.package("kavrion-module-demo", "1-1", None);

    // ── kavrion-kernel: scriptlet skipped, allowed hook runs, denied hooks
    //    and commands skipped, kernel-sync action executed ────────────────
    let install = fixture.run(&["install", kernel.to_str().unwrap()]);
    let out = stdout(&install);
    assert!(
        install.status.success(),
        "kavrion-kernel install failed: {}\n{out}",
        stderr(&install)
    );
    assert!(
        out.contains(":: policy: scriptlet skipped for kavrion-kernel"),
        "missing scriptlet policy log: {out}"
    );
    assert!(
        !scriptlet_marker.exists(),
        "policy-skipped scriptlet must not run"
    );
    assert!(allowed_marker.exists(), "allowed ALPM hook must run");
    assert!(
        !denied_command_marker.exists(),
        "command denied by policy must not run"
    );
    assert!(
        out.contains("ALPM hook 30-denied-command.hook skipped"),
        "missing denied-command log: {out}"
    );
    assert!(
        out.contains("ALPM hook 40-mkinitcpio.hook skipped"),
        "missing mkinitcpio log: {out}"
    );
    assert!(
        fixture
            .root
            .join("usr/share/kavrion-kernel/marker")
            .exists(),
        "package payload extraction must not be affected"
    );
    assert!(
        x_marker.exists(),
        "fake x must be invoked by kernel-sync action"
    );
    assert!(
        out.contains(":: policy: action kernel-sync for kavrion-kernel (install): ok"),
        "missing kernel-sync log: {out}"
    );

    let journals = Journal::list(&fixture.db_path.join("journal")).expect("journals");
    let latest = journals.first().expect("journal");
    let action = latest
        .actions
        .iter()
        .find(|action| action.action == "kernel-sync")
        .expect("kernel-sync action in journal");
    assert_eq!(action.package, "kavrion-kernel");
    assert_eq!(action.operation, "install");
    assert!(action.result.starts_with("ok"), "{:?}", latest.actions);

    // ── linux --force: explicit block overridden, kernel hook denied ────
    let force = fixture.run(&["install", "--force", linux.to_str().unwrap()]);
    let out = stdout(&force);
    assert!(
        force.status.success(),
        "linux --force failed: {}",
        stderr(&force)
    );
    assert!(
        out.contains(":: policy: policy rule block-arch-kernels overridden by --force"),
        "missing --force warning: {out}"
    );
    assert!(
        out.contains("ALPM hook 10-linux.hook skipped"),
        "missing denied-target log: {out}"
    );
    assert!(
        !denied_target_marker.exists(),
        "hook targeting linux must not run"
    );

    // ── kavrion-kernel-policy: policy-reload action ─────────────────────
    let reload = fixture.run(&["install", policy_pkg.to_str().unwrap()]);
    let out = stdout(&reload);
    assert!(
        reload.status.success(),
        "policy package install failed: {}",
        stderr(&reload)
    );
    assert!(
        out.contains(":: policy: action policy-reload for kavrion-kernel-policy (install): ok"),
        "missing policy-reload log: {out}"
    );

    // ── module-index action: regenerate the index, no external command ──
    let module_install = fixture.run(&["install", module.to_str().unwrap()]);
    let out = stdout(&module_install);
    assert!(
        module_install.status.success(),
        "module package install failed: {}",
        stderr(&module_install)
    );
    assert!(
        out.contains(":: policy: action module-index for kavrion-module-demo (install): ok"),
        "missing module-index action log: {out}"
    );
    let index = fixture.root.join("usr/lib/kavrion/modules/modules.dep");
    assert!(index.is_file(), "module-index must write modules.dep");
    let journals = Journal::list(&fixture.db_path.join("journal")).expect("journals");
    let latest = journals.first().expect("journal");
    let action = latest
        .actions
        .iter()
        .find(|action| action.action == "module-index")
        .expect("module-index action in journal");
    assert!(action.result.starts_with("ok"), "{:?}", latest.actions);
}

#[test]
fn disabled_mode_runs_scriptlets_and_hooks_without_policy_actions() {
    let fixture = Fixture::new();

    let allowed_marker = fixture.out("generic-allowed-hook-ran");
    let denied_marker = fixture.out("generic-denied-hook-ran");
    let x_marker = fixture.out("generic-x-ran");

    let allowed_hook = fixture.script(
        "generic-allowed-hook.sh",
        &format!("#!/bin/sh\ntouch '{}'\n", allowed_marker.display()),
    );
    // This hook would be denied by `deny_commands` in the Kavrion policy.
    let denied_hook = fixture.script(
        "generic-denied-hook.sh",
        &format!("#!/bin/sh\ntouch '{}'\n", denied_marker.display()),
    );
    let _x = fixture.bin_script("x", &format!("#!/bin/sh\ntouch '{}'\n", x_marker.display()));
    fixture.hook(
        "10-generic-allowed",
        "kavrion-kernel",
        &allowed_hook.display().to_string(),
    );
    fixture.hook(
        "20-generic-denied-command",
        "kavrion-kernel",
        &denied_hook.display().to_string(),
    );

    let script = "post_install() { :; }\n";
    let kernel = fixture.package("kavrion-kernel", "1.0-1", Some(script));
    let linux = fixture.package("linux", "7.3.8-1", None);

    let install = fixture.run_generic(&["install", kernel.to_str().expect("package path")]);
    let out = stdout(&install);
    assert!(
        install.status.success(),
        "generic install failed: {}\n{out}",
        stderr(&install)
    );
    // Scriptlets that do not exist in the test root cannot run as non-root
    // (chroot needs privileges), but no policy may skip or mark them.
    assert!(!out.contains("scriptlet skipped"), "{out}");
    assert!(allowed_marker.exists(), "generic ALPM hook must run");
    assert!(
        denied_marker.exists(),
        "without a policy no hook command is denied"
    );
    assert!(
        !x_marker.exists(),
        "no Kavrion action may run without a policy"
    );
    assert!(!out.contains(":: policy:"), "{out}");
    assert!(!out.contains("Kernel policy"), "{out}");

    let journals = Journal::list(&fixture.db_path.join("journal")).expect("journals");
    let latest = journals.first().expect("journal");
    assert!(
        latest.actions.is_empty(),
        "disabled mode must not record actions: {:?}",
        latest.actions
    );

    // `--force` keeps its generic meaning and is not attributed to a policy.
    let forced =
        fixture.run_generic(&["install", "--force", linux.to_str().expect("package path")]);
    assert!(
        forced.status.success(),
        "generic --force install failed: {}",
        stderr(&forced)
    );
    assert!(!stdout(&forced).contains("policy --force"));
    let journals = Journal::list(&fixture.db_path.join("journal")).expect("journals");
    let latest = journals.first().expect("journal");
    assert!(
        latest.forced.is_empty(),
        "disabled mode must not journal policy --force: {:?}",
        latest.forced
    );
}
