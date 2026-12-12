//! `xpm kavrion` CLI behavior against a temporary root.
//!
//! The fixture writes the policy, profile, kernel ABI and a synthetic module
//! directly; no host files, network or kernel loading are involved.

use std::fs;
use std::path::{Path, PathBuf};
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
provider_conflicts = ["linux", "linux-lts"]

[profiles.kavrion]
arch_repositories = false

[profiles.arch-compat]
arch_repositories = true
linux_headers = "deny-unless-forced"

[[rules]]
id = "block-arch-kernels"
action = "block"
reason = "Kavrion uses kavrion-kernel"
packages = ["linux", "linux-lts"]
patterns = ["linux-*"]
exceptions = ["linux-firmware", "linux-firmware-*", "linux-api-headers"]

[[rules]]
id = "protect-kavrion-core"
action = "protect"
reason = "Kavrion core packages cannot be removed without --force"
packages = ["kavrion-kernel", "kavrion-kernel-policy"]

[[rules]]
id = "require-kernel-provider"
action = "require"
reason = "this package set needs a kernel provider"
depends = ["linux"]
provider = "kavrion-kernel"
"#;

const MODULE: &str = r#"
schema = 1
name = "virtio-net"
version = "1.2.3"
release = 1
description = "Synthetic Kavrion network module"
license = "GPL-2.0-only"
kernel = "7.3.8-kavrion"
abi_major = 1
abi_minor = 0
"#;

struct Fixture {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let tmp = tempfile::TempDir::new().expect("tmp");
        let root = tmp.path().join("root");
        for directory in [
            root.join("usr/share/kavrion/kernel-policy"),
            root.join("etc/kavrion"),
            root.join("usr/lib/kavrion/kernel/7.3.8-kavrion"),
            root.join("usr/lib/kavrion/modules/7.3.8-kavrion"),
            root.join("var/lib/xpm/local"),
        ] {
            fs::create_dir_all(directory).expect("dir");
        }
        fs::write(
            root.join("usr/share/kavrion/kernel-policy/policy.toml"),
            POLICY,
        )
        .expect("policy");
        fs::write(root.join("etc/kavrion/profile"), "kavrion\n").expect("profile");
        fs::write(
            root.join("usr/lib/kavrion/kernel/7.3.8-kavrion/module-abi"),
            "KMA 1.2\n",
        )
        .expect("module-abi");
        fs::write(
            root.join("usr/lib/kavrion/modules/7.3.8-kavrion/virtio-net.toml"),
            MODULE,
        )
        .expect("metadata");
        fs::write(
            root.join("usr/lib/kavrion/modules/7.3.8-kavrion/virtio-net.kmod"),
            b"ELF",
        )
        .expect("kmod");
        Self { _tmp: tmp, root }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_xpm"));
        command
            .arg("--root")
            .arg(&self.root)
            .args(args)
            .env_remove("XPM_KERNEL_POLICY")
            .env_remove("XPM_KERNEL_POLICY_DIR")
            .env_remove("XPM_KAVRION_PROFILE")
            .env_remove("XPM_KAVRION");
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().expect("run xpm")
    }

    fn run_env(&self, args: &[&str], envs: &[(&str, &str)]) -> Output {
        let mut command = self.command(args);
        for (key, value) in envs {
            command.env(key, value);
        }
        command.output().expect("run xpm")
    }

    fn write(&self, relative: &str, contents: &str) {
        let path = self.root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("parent");
        }
        fs::write(path, contents).expect("write");
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn json(output: &Output) -> serde_json::Value {
    serde_json::from_str(&stdout(output)).expect("valid JSON output")
}

#[test]
fn status_reports_policy_profile_provider_and_modules() {
    let fixture = Fixture::new();
    fixture.write("var/lib/xpm/local/kavrion-kernel/version", "0.1.0-1\n");

    let output = fixture.run(&["kavrion", "status", "--json"]);
    assert!(
        output.status.success(),
        "status failed: {}",
        stderr(&output)
    );
    let value = json(&output);
    assert_eq!(value["enabled"], true);
    assert_eq!(value["activation"], "profile-file");
    assert_eq!(value["profile"], "kavrion");
    assert_eq!(value["policy"]["valid"], true);
    assert_eq!(value["policy"]["applied"], true);
    assert_eq!(value["policy"]["schema"], 1);
    assert_eq!(value["policy"]["rules"], 3);
    assert_eq!(value["provider"]["name"], "kavrion-kernel");
    assert_eq!(value["provider"]["installed"], true);
    assert_eq!(value["provider"]["installed_version"], "0.1.0-1");
    assert_eq!(value["modules"]["count"], 1);
    assert_eq!(value["modules"]["issues"], 0);
    assert!(value["protected_packages"]
        .as_array()
        .expect("protected")
        .iter()
        .any(|package| package == "kavrion-kernel"));
}

#[test]
fn profile_query_change_dry_run_and_validation() {
    let fixture = Fixture::new();
    let active = fixture.run(&["kavrion", "profile", "--json"]);
    assert!(active.status.success(), "{}", stderr(&active));
    assert_eq!(json(&active)["profile"], "kavrion");

    let dry = fixture.run(&["kavrion", "profile", "arch-compat", "--dry-run", "--json"]);
    assert!(dry.status.success(), "{}", stderr(&dry));
    let dry = json(&dry);
    assert_eq!(dry["profile"], "arch-compat");
    assert_eq!(dry["changed"], true);
    assert_eq!(dry["written"], false);
    assert_eq!(
        fs::read_to_string(fixture.root.join("etc/kavrion/profile")).expect("profile"),
        "kavrion\n"
    );

    let set = fixture.run(&["kavrion", "profile", "arch-compat", "--json"]);
    assert!(set.status.success(), "{}", stderr(&set));
    let set = json(&set);
    assert_eq!(set["written"], true);
    assert_eq!(
        fs::read_to_string(fixture.root.join("etc/kavrion/profile")).expect("profile"),
        "arch-compat\n"
    );

    let again = fixture.run(&["kavrion", "profile", "arch-compat", "--json"]);
    assert!(again.status.success(), "{}", stderr(&again));
    assert_eq!(json(&again)["changed"], false);

    let unknown = fixture.run(&["kavrion", "profile", "nope"]);
    assert!(!unknown.status.success());
    let error = stderr(&unknown);
    assert!(error.contains("unknown Kavrion profile 'nope'"), "{error}");
    assert!(error.contains("arch-compat"), "{error}");
}

#[test]
fn policy_show_check_and_rules_validate_the_file() {
    let fixture = Fixture::new();

    let check = fixture.run(&["kavrion", "policy", "check", "--json"]);
    assert!(check.status.success(), "{}", stderr(&check));
    let check = json(&check);
    assert_eq!(check["valid"], true);
    assert_eq!(check["schema"], 1);
    assert_eq!(check["rules"], 3);

    let show = fixture.run(&["kavrion", "policy", "show", "--json"]);
    assert!(show.status.success(), "{}", stderr(&show));
    let show = json(&show);
    assert_eq!(show["name"], "kavrion-kernel-policy");
    assert_eq!(show["kernel"]["provider"], "kavrion-kernel");

    let rules = fixture.run(&["kavrion", "policy", "rules", "--json"]);
    assert!(rules.status.success(), "{}", stderr(&rules));
    let rules = json(&rules);
    assert!(rules["profiles"].get("kavrion").is_some());
    assert_eq!(rules["rules"].as_array().expect("rules").len(), 3);

    fixture.write(
        "usr/share/kavrion/kernel-policy/policy.toml",
        &POLICY.replace("schema = 1", "schema = 2"),
    );
    let invalid = fixture.run(&["kavrion", "policy", "check"]);
    assert!(!invalid.status.success());
    assert!(stderr(&invalid).contains("unsupported policy schema 2"));
}

#[test]
fn modules_list_check_and_index_are_stable() {
    let fixture = Fixture::new();
    let module_path = fixture
        .root
        .join("usr/lib/kavrion/modules/7.3.8-kavrion/virtio-net.kmod");

    let list = fixture.run(&["kavrion", "modules", "list", "--json"]);
    assert!(list.status.success(), "{}", stderr(&list));
    let list = json(&list);
    assert_eq!(list["modules"].as_array().expect("modules").len(), 1);
    assert_eq!(list["modules"][0]["name"], "virtio-net");
    assert_eq!(list["modules"][0]["abi"], "1.0");
    assert_eq!(list["modules"][0]["valid"], true);

    let check = fixture.run(&["kavrion", "modules", "check", "--json"]);
    assert!(check.status.success(), "{}", stderr(&check));
    let check = json(&check);
    assert_eq!(check["ok"], true);
    assert_eq!(check["checked"], 1);

    let index = fixture.run(&["kavrion", "modules", "index", "--json"]);
    assert!(index.status.success(), "{}", stderr(&index));
    let index = json(&index);
    assert_eq!(index["entries"], 1);
    assert_eq!(index["changed"], true);
    let index_path = fixture.root.join("usr/lib/kavrion/modules/modules.dep");
    assert_eq!(
        fs::read_to_string(&index_path).expect("index"),
        "virtio-net\t1.2.3\t7.3.8-kavrion\t7.3.8-kavrion/virtio-net.kmod\n"
    );

    let again = fixture.run(&["kavrion", "modules", "index", "--json"]);
    assert!(again.status.success(), "{}", stderr(&again));
    assert_eq!(json(&again)["changed"], false);

    // ABI mismatch: check reports the issue and exits non-zero. Index
    // generation only depends on metadata, so it stays stable.
    fixture.write("usr/lib/kavrion/kernel/7.3.8-kavrion/module-abi", "KMA 2\n");
    let invalid = fixture.run(&["kavrion", "modules", "check", "--json"]);
    assert!(!invalid.status.success());
    let invalid = json(&invalid);
    assert_eq!(invalid["ok"], false);
    assert!(invalid["issues"]
        .as_array()
        .expect("issues")
        .iter()
        .any(|issue| issue["message"]
            .as_str()
            .unwrap_or_default()
            .contains("incompatible")));

    let index_again = fixture.run(&["kavrion", "modules", "index", "--json"]);
    assert!(index_again.status.success(), "{}", stderr(&index_again));
    assert_eq!(json(&index_again)["changed"], false);
    assert_eq!(
        fs::read_to_string(&index_path).expect("index"),
        "virtio-net\t1.2.3\t7.3.8-kavrion\t7.3.8-kavrion/virtio-net.kmod\n"
    );

    // The file still exists so the fixture does not silently lose it.
    assert!(module_path.is_file());
}

#[test]
fn providers_map_linux_and_blocked_kernels() {
    let fixture = Fixture::new();
    let output = fixture.run(&["kavrion", "providers", "--json"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let value = json(&output);
    assert_eq!(value["provider"], "kavrion-kernel");
    assert_eq!(value["provides"][0], "linux");
    let blocked = value["blocked_kernels"].as_array().expect("blocked");
    assert!(blocked.iter().any(|name| name == "linux"));
    assert!(!blocked.iter().any(|name| name == "linux-firmware"));
    assert!(value["blocked_patterns"]
        .as_array()
        .expect("patterns")
        .iter()
        .any(|pattern| pattern == "linux-*"));
}

#[test]
fn missing_policy_falls_back_to_the_builtin_floor() {
    let fixture = Fixture::new();
    fs::remove_file(
        fixture
            .root
            .join("usr/share/kavrion/kernel-policy/policy.toml"),
    )
    .expect("remove policy");

    let status = fixture.run(&["kavrion", "status", "--json"]);
    assert!(status.status.success(), "{}", stderr(&status));
    let status = json(&status);
    assert_eq!(status["policy"]["valid"], true);
    assert_eq!(status["policy"]["source"], "builtin");

    let check = fixture.run(&["kavrion", "policy", "check"]);
    assert!(check.status.success(), "{}", stderr(&check));
    assert!(stdout(&check).contains("policy OK"));
}

#[test]
fn profile_is_written_under_the_requested_root_only() {
    let fixture = Fixture::new();
    let before = Path::new("/etc/kavrion/profile");
    let host_profile = fs::read_to_string(before).ok();

    let output = fixture.run(&["kavrion", "profile", "arch-compat"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        fs::read_to_string(fixture.root.join("etc/kavrion/profile")).expect("profile"),
        "arch-compat\n"
    );
    assert_eq!(fs::read_to_string(before).ok(), host_profile);
}

#[test]
fn status_reports_disabled_mode_and_builtin_reference() {
    let fixture = Fixture::new();

    // XPM_KAVRION=0 wins over the root policy/profile files.
    let forced_off = fixture.run_env(&["kavrion", "status", "--json"], &[("XPM_KAVRION", "0")]);
    assert!(
        forced_off.status.success(),
        "status failed: {}",
        stderr(&forced_off)
    );
    let value = json(&forced_off);
    assert_eq!(value["enabled"], false);
    assert_eq!(value["activation"], "forced-off");
    assert_eq!(value["policy"]["source"], "builtin");
    assert_eq!(value["policy"]["applied"], false);
    assert_eq!(value["policy"]["version"], "builtin");
    assert_eq!(value["policy"]["name"], "kavrion-kernel-policy");

    let text = fixture.run_env(&["kavrion", "status"], &[("XPM_KAVRION", "0")]);
    let out = stdout(&text);
    assert!(text.status.success(), "status failed: {}", stderr(&text));
    assert!(out.contains("Kavrion mode: disabled (forced-off)"), "{out}");
    assert!(out.contains("built-in reference; not applied"), "{out}");

    // Without force and without root files, Kavrion is off by default.
    fs::remove_file(fixture.root.join("etc/kavrion/profile")).expect("remove profile");
    fs::remove_file(
        fixture
            .root
            .join("usr/share/kavrion/kernel-policy/policy.toml"),
    )
    .expect("remove policy");
    let absent = fixture.run(&["kavrion", "status", "--json"]);
    assert!(absent.status.success(), "{}", stderr(&absent));
    let value = json(&absent);
    assert_eq!(value["enabled"], false);
    assert_eq!(value["activation"], "absent");
    assert_eq!(value["policy"]["source"], "builtin");
    assert_eq!(value["policy"]["applied"], false);
}
