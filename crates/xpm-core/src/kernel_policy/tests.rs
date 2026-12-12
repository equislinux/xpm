use super::*;
use crate::resolver::Version;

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
id = "block-kernels"
action = "block"
reason = "use kavrion-kernel"
packages = ["linux"]
patterns = ["linux-*"]
exceptions = ["linux-firmware", "linux-firmware-*", "linux-api-headers"]

[[rules]]
id = "require-provider"
action = "require"
reason = "kernel provider required"
depends = ["linux"]
provider = "kavrion-kernel"

[hooks]
deny_targets = ["linux*"]
deny_commands = ["/usr/bin/mkinitcpio"]
skip_scriptlets = ["kavrion-kernel", "kavrion-module-*"]

[[actions]]
package = "kavrion-kernel"
action = "kernel-sync"
operations = ["install", "upgrade"]

[[actions]]
package = "kavrion-module-*"
action = "module-index"
operations = ["install", "upgrade", "remove"]
"#;

fn candidate(name: &str, depends: &[&str], provides: &[&str]) -> PackageCandidate {
    PackageCandidate {
        name: name.to_string(),
        version: Version::parse("1.0-1"),
        repo: Some("test".to_string()),
        depends: depends
            .iter()
            .map(|dep| crate::resolver::DepConstraint::parse(dep))
            .collect(),
        conflicts: Vec::new(),
        provides: provides
            .iter()
            .map(|provide| crate::resolver::DepConstraint::parse(provide))
            .collect(),
        replaces: Vec::new(),
        optdepends: Vec::new(),
    }
}

#[test]
fn builtin_blocks_arch_kernels_but_not_firmware() {
    let policy = KernelPolicy::builtin();
    assert!(policy.rules.iter().any(|rule| rule.matches_name("linux")));
    assert!(policy
        .rules
        .iter()
        .any(|rule| rule.matches_name("linux-zen")));
    assert!(!policy
        .rules
        .iter()
        .any(|rule| rule.matches_name("linux-firmware")));
    assert!(!policy
        .rules
        .iter()
        .any(|rule| rule.matches_name("kavrion-kernel")));
}

#[test]
fn parses_and_validates_policy() {
    let policy = KernelPolicy::parse(POLICY).expect("valid policy");
    assert_eq!(policy.schema, 1);
    assert!(policy.profiles.contains_key("arch-compat"));
    assert_eq!(
        policy.profile("kavrion").expect("profile").linux_headers,
        "deny"
    );
}

#[test]
fn rejects_unknown_schema_and_duplicate_rules() {
    let bad_schema = POLICY.replace("schema = 1", "schema = 2");
    assert!(KernelPolicy::parse(&bad_schema).is_err());

    let duplicate = POLICY.replace("id = \"require-provider\"", "id = \"block-kernels\"");
    assert!(KernelPolicy::parse(&duplicate).is_err());
}

#[test]
fn explicit_linux_is_blocked_and_force_warns() {
    let policy = KernelPolicy::parse(POLICY).expect("policy");
    let specs = vec!["linux".to_string()];
    let err = policy
        .check_requirements("kavrion", &specs, false)
        .expect_err("linux must be blocked");
    assert!(err.to_string().contains("blocked by policy"));

    let warnings = policy
        .check_requirements("kavrion", &specs, true)
        .expect("force overrides");
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("--force"));
}

#[test]
fn firmware_and_api_headers_are_exceptions() {
    let policy = KernelPolicy::parse(POLICY).expect("policy");
    let specs = vec![
        "linux-firmware".to_string(),
        "linux-api-headers".to_string(),
        "linux-firmware-extra".to_string(),
    ];
    policy
        .check_requirements("kavrion", &specs, false)
        .expect("exceptions are allowed");
}

#[test]
fn plan_resolves_linux_dependency_with_provider() {
    let policy = KernelPolicy::parse(POLICY).expect("policy");
    let plan = vec![
        (candidate("base", &["linux"], &[]), false, false),
        (candidate("kavrion-kernel", &[], &["linux"]), false, false),
    ];
    policy
        .check_plan("kavrion", &plan, false)
        .expect("provider satisfies linux");
}

#[test]
fn plan_without_provider_fails_require_rule() {
    let policy = KernelPolicy::parse(POLICY).expect("policy");
    let plan = vec![(candidate("base", &["linux"], &[]), false, false)];
    let err = policy
        .check_plan("kavrion", &plan, false)
        .expect_err("missing provider");
    assert!(err.to_string().contains("kavrion-kernel"));
}

#[test]
fn provider_is_not_blocked_by_its_name() {
    let policy = KernelPolicy::parse(POLICY).expect("policy");
    let plan = vec![(candidate("kavrion-kernel", &[], &["linux"]), false, false)];
    policy
        .check_plan("kavrion", &plan, false)
        .expect("provider is allowed");
}

#[test]
fn plan_blocks_a_kernel_candidate() {
    let policy = KernelPolicy::parse(POLICY).expect("policy");
    let plan = vec![(candidate("linux-zen", &[], &[]), false, false)];
    let err = policy
        .check_plan("kavrion", &plan, false)
        .expect_err("linux-zen must be blocked");
    assert!(err.to_string().contains("blocked by policy"));

    policy
        .check_plan("kavrion", &plan, true)
        .expect("force allows it");
}

#[test]
fn blocked_candidates_are_filtered_before_resolution() {
    let policy = KernelPolicy::parse(POLICY).expect("policy");
    assert!(!policy.candidate_allowed("kavrion", "linux", false));
    assert!(!policy.candidate_allowed("kavrion", "linux-zen", false));
    assert!(policy.candidate_allowed("kavrion", "linux", true));

    // The provider and the firmware/headers exceptions stay in the pool.
    assert!(policy.candidate_allowed("kavrion", "kavrion-kernel", false));
    assert!(policy.candidate_allowed("kavrion", "linux-firmware", false));
    assert!(policy.candidate_allowed("kavrion", "linux-api-headers", false));
}

#[test]
fn versioned_and_repo_prefixed_kernel_request_is_blocked() {
    let policy = KernelPolicy::parse(POLICY).expect("policy");
    for spec in ["extra/linux>=6.0", "linux=7.3.8.arch1-1"] {
        let err = policy
            .check_requirements("kavrion", &[spec.to_string()], false)
            .expect_err("versioned kernel request must be blocked");
        assert!(err.to_string().contains("blocked by policy"), "{err}");
    }

    let warnings = policy
        .check_requirements("kavrion", &["extra/linux".to_string()], true)
        .expect("force overrides block");
    assert_eq!(warnings.len(), 1);
}

#[test]
fn deny_is_never_overridden_by_force() {
    let policy = KernelPolicy::parse(&format!(
        "{POLICY}\n[[rules]]\nid = \"deny-bad\"\naction = \"deny\"\n\
         reason = \"never allowed\"\npackages = [\"bad-pkg\"]\n"
    ))
    .expect("policy");

    for force in [false, true] {
        let err = policy
            .check_requirements("kavrion", &["bad-pkg".to_string()], force)
            .expect_err("deny must not depend on --force");
        assert!(err.to_string().contains("denied by policy"), "{err}");

        let plan = vec![(candidate("bad-pkg", &[], &[]), false, false)];
        let err = policy
            .check_plan("kavrion", &plan, force)
            .expect_err("deny must block the plan");
        assert!(err.to_string().contains("denied by policy"), "{err}");

        assert!(!policy.candidate_allowed("kavrion", "bad-pkg", force));
    }
}

#[test]
fn installed_kernel_is_not_rechecked() {
    let policy = KernelPolicy::parse(POLICY).expect("policy");
    let plan = vec![(candidate("linux", &[], &[]), false, true)];
    policy
        .check_plan("kavrion", &plan, false)
        .expect("installed packages are not a new install");
}

#[test]
fn hook_policy_and_actions() {
    let policy = KernelPolicy::parse(POLICY).expect("policy");
    assert!(policy
        .hook_denied(Some("linux-lts"), None)
        .expect("denied")
        .contains("linux-lts"));
    assert!(policy
        .hook_denied(None, Some("/usr/bin/mkinitcpio"))
        .is_some());
    assert!(policy.hook_denied(Some("bash"), None).is_none());
    assert!(policy.scriptlet_skipped("kavrion-kernel"));
    assert!(policy.scriptlet_skipped("kavrion-module-demo"));
    assert!(!policy.scriptlet_skipped("bash"));
    let action = policy
        .action_for("kavrion-kernel", "install")
        .expect("action");
    assert_eq!(action.action, "kernel-sync");
    assert!(policy.action_for("kavrion-kernel", "remove").is_none());
    let module_action = policy
        .action_for("kavrion-module-virtio-net", "install")
        .expect("module action");
    assert_eq!(module_action.action, "module-index");
    assert!(policy
        .action_for("kavrion-module-virtio-net", "remove")
        .is_some());
    assert!(policy.action_for("kavrion-kernel", "install").is_some());
}

#[test]
fn overlay_adds_rules_and_hooks() {
    let mut policy = KernelPolicy::parse(POLICY).expect("policy");
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("10-local.toml"),
        r#"
[[rules]]
id = "deny-something"
action = "deny"
reason = "local rule"
packages = ["bad-pkg"]

[hooks]
deny_commands = ["/usr/bin/evil"]
"#,
    )
    .expect("overlay");
    policy.apply_overlays(dir.path()).expect("apply overlay");
    policy.validate().expect("still valid");
    assert!(policy.rules.iter().any(|rule| rule.id == "deny-something"));
    assert!(policy.hook_denied(None, Some("/usr/bin/evil")).is_some());
}

#[test]
fn overlay_cannot_weaken_the_builtin_floor() {
    let mut policy = KernelPolicy::builtin();
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("99-allow-linux.toml"),
        r#"
[[rules]]
id = "allow-linux"
action = "allow"
reason = "attempt to re-enable Arch kernels"
packages = ["linux"]
patterns = ["linux-*"]
"#,
    )
    .expect("overlay");

    policy.apply_overlays(dir.path()).expect("apply overlay");
    policy.validate().expect("overlay is still schema-valid");

    assert!(!policy.candidate_allowed("kavrion", "linux", false));
    assert!(!policy.candidate_allowed("kavrion", "linux-zen", false));
    assert!(policy.candidate_allowed("kavrion", "linux", true));
}

#[test]
fn removal_protect_requires_force_but_deny_never() {
    let policy = KernelPolicy::parse(&format!(
        "{POLICY}\n[[rules]]\nid = \"protect-core\"\naction = \"protect\"\n\
         reason = \"core package\"\npackages = [\"kavrion-kernel\"]\n\
         \n[[rules]]\nid = \"deny-bad\"\naction = \"deny\"\n\
         reason = \"never allowed\"\npackages = [\"bad-pkg\"]\n"
    ))
    .expect("policy");

    let kernel = vec!["kavrion-kernel".to_string()];
    let err = policy
        .check_removals("kavrion", &kernel, false)
        .expect_err("protected removal must fail");
    assert!(err.to_string().contains("protected by policy"), "{err}");

    let warnings = policy
        .check_removals("kavrion", &kernel, true)
        .expect("force overrides protect");
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("--force"));

    let bad = vec!["bad-pkg".to_string()];
    for force in [false, true] {
        let err = policy
            .check_removals("kavrion", &bad, force)
            .expect_err("deny must block removal");
        assert!(err.to_string().contains("denied by policy"), "{err}");
    }

    // The install-side `block` rule must not prevent removing linux.
    policy
        .check_removals("kavrion", &["linux".to_string()], false)
        .expect("block is an install rule, not a removal rule");
}

#[test]
fn versioned_linux_request_explains_provider_and_assume_installed() {
    let policy = KernelPolicy::parse(POLICY).expect("policy");
    let error = policy
        .check_requirements("kavrion", &["linux>=6.0".to_string()], false)
        .expect_err("versioned linux must be rejected");
    let message = error.to_string();
    assert!(message.contains("kavrion-kernel"), "{message}");
    assert!(message.contains("without a version"), "{message}");
    assert!(
        message.contains("--assume-installed linux=<version>"),
        "{message}"
    );
    assert!(message.contains("--force"), "{message}");
}

#[test]
fn assumed_linux_version_satisfies_the_explicit_request() {
    let policy = KernelPolicy::parse(POLICY).expect("policy");
    let assumed = crate::resolver::assume_installed_candidates(&["linux=6.12.1".to_string()])
        .expect("assumed");
    let warnings = policy
        .check_requirements_with_assumed("kavrion", &["linux>=6.0".to_string()], &assumed, false)
        .expect("assumed version satisfies the constraint");
    assert!(warnings.is_empty(), "{warnings:?}");

    let error = policy
        .check_requirements_with_assumed("kavrion", &["linux>=7.0".to_string()], &assumed, false)
        .expect_err("assumed version is too old");
    assert!(
        error.to_string().contains("versioned kernel request"),
        "{error}"
    );
}

#[test]
fn direct_versioned_linux_dependency_names_the_declaring_package() {
    let policy = KernelPolicy::parse(POLICY).expect("policy");
    let packages = vec![(
        "nvidia-open".to_string(),
        vec!["linux>=6.0".to_string(), "nvidia-utils".to_string()],
    )];
    let error = policy
        .check_direct_versioned_linux_dependencies(&packages, &[], false)
        .expect_err("direct versioned dependency must be diagnosed");
    let message = error.to_string();
    assert!(message.contains("nvidia-open"), "{message}");
    assert!(message.contains("linux>=6.0"), "{message}");
    assert!(message.contains("--assume-installed"), "{message}");

    let assumed = crate::resolver::assume_installed_candidates(&["linux=6.12.1".to_string()])
        .expect("assumed");
    assert!(policy
        .check_direct_versioned_linux_dependencies(&packages, &assumed, false)
        .expect("assumed version satisfies it")
        .is_empty());

    let warnings = policy
        .check_direct_versioned_linux_dependencies(&packages, &[], true)
        .expect("--force allows an Arch kernel");
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("--force"), "{warnings:?}");
}

#[test]
fn lists_protected_packages_and_blocked_kernels() {
    let policy = KernelPolicy::parse(POLICY).expect("policy");
    let protected = policy.protected_packages("kavrion");
    assert!(protected.is_empty(), "{protected:?}");

    let blocked = policy.blocked_kernels("kavrion");
    assert!(blocked.contains(&"linux".to_string()), "{blocked:?}");
    assert!(
        !blocked.contains(&"linux-firmware".to_string()),
        "{blocked:?}"
    );
    let patterns = policy.blocked_kernel_patterns("kavrion");
    assert!(patterns.contains(&"linux-*".to_string()), "{patterns:?}");
    assert!(!policy.kernel_provides("linux-lts"));
}
