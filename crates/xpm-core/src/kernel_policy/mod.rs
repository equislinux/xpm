//! Kavrion kernel policy engine.
//!
//! `kavrion-kernel-policy` ships data, not code. This module parses and
//! validates that data and exposes the checks xpm needs: explicit request
//! blocking, plan validation, hook filtering and built-in transaction actions.
//!
//! The built-in floor always blocks Arch kernel packages unless `--force` is
//! given; a missing policy package cannot silently re-enable Linux kernels.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{XpmError, XpmResult};
use crate::resolver::{DepConstraint, PackageCandidate, Requirement};

pub const DEFAULT_POLICY_PATH: &str = "/usr/share/kavrion/kernel-policy/policy.toml";
pub const DEFAULT_OVERRIDE_DIR: &str = "/etc/kavrion/kernel-policy.d";
pub const DEFAULT_PROFILE_PATH: &str = "/etc/kavrion/profile";
pub const SCHEMA_VERSION: u32 = 1;

const PROFILE_KAVRION: &str = "kavrion";
const PROFILE_ARCH_COMPAT: &str = "arch-compat";

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct KernelPolicy {
    pub schema: u32,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub defaults: Defaults,
    #[serde(default)]
    pub kernel: KernelSection,
    #[serde(default)]
    pub profiles: BTreeMap<String, Profile>,
    #[serde(default)]
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub hooks: Hooks,
    #[serde(default)]
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Defaults {
    pub profile: String,
    pub require_policy: bool,
}

impl Default for Defaults {
    fn default() -> Self {
        Self {
            profile: PROFILE_KAVRION.to_string(),
            require_policy: false,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct KernelSection {
    pub provider: String,
    pub provider_provides: Vec<String>,
    pub provider_conflicts: Vec<String>,
}

impl Default for KernelSection {
    fn default() -> Self {
        Self {
            provider: "kavrion-kernel".to_string(),
            provider_provides: vec!["linux".to_string()],
            provider_conflicts: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Profile {
    pub arch_repositories: bool,
    pub kernel_provider: String,
    pub modules: String,
    pub dkms: String,
    pub linux_firmware: String,
    pub linux_api_headers: String,
    pub linux_headers: String,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            arch_repositories: false,
            kernel_provider: "kavrion-kernel".to_string(),
            modules: "signed".to_string(),
            dkms: "warn".to_string(),
            linux_firmware: "optional".to_string(),
            linux_api_headers: "optional".to_string(),
            linux_headers: "deny".to_string(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Rule {
    pub id: String,
    pub action: String,
    pub reason: String,
    pub packages: Vec<String>,
    pub patterns: Vec<String>,
    pub exceptions: Vec<String>,
    pub provides: Vec<String>,
    pub depends: Vec<String>,
    pub repos: Vec<String>,
    pub profiles: Vec<String>,
    pub provider: Option<String>,
    pub operations: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Hooks {
    pub deny_targets: Vec<String>,
    pub deny_commands: Vec<String>,
    pub skip_scriptlets: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Action {
    pub package: String,
    pub action: String,
    pub operations: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
struct PolicyOverlay {
    rules: Vec<Rule>,
    hooks: Option<Hooks>,
    actions: Vec<Action>,
}

/// A policy loaded for an explicit filesystem root.
///
/// `path` is the file that was read (or the default location when the
/// built-in floor is active), and `builtin` tells callers whether the
/// `kavrion-kernel-policy` package was found.
#[derive(Debug, Clone)]
pub struct LoadedPolicy {
    pub policy: KernelPolicy,
    pub path: PathBuf,
    pub override_dir: PathBuf,
    pub builtin: bool,
}

const RULE_ACTIONS: &[&str] = &[
    "block", "protect", "warn", "require", "map", "deny", "allow",
];
const HOOK_ACTIONS: &[&str] = &["kernel-sync", "policy-reload", "module-index", "boot-sync"];
const OPERATIONS: &[&str] = &["install", "upgrade", "remove", "replace"];

impl KernelPolicy {
    pub fn parse(input: &str) -> XpmResult<Self> {
        let policy: Self =
            toml::from_str(input).map_err(|e| XpmError::Policy(format!("invalid TOML: {e}")))?;
        policy.validate()?;
        Ok(policy)
    }

    pub fn load(path: &Path) -> XpmResult<Self> {
        let text = fs::read_to_string(path)
            .map_err(|e| XpmError::Policy(format!("cannot read policy {}: {e}", path.display())))?;
        Self::parse(&text)
    }

    /// Load the installed policy, applying local overlays. If the package is
    /// not installed, return the built-in safety floor.
    pub fn load_system() -> XpmResult<Self> {
        let explicit = std::env::var_os("XPM_KERNEL_POLICY");
        let path = explicit
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_POLICY_PATH));

        let mut policy = if path.exists() {
            Self::load(&path)?
        } else if explicit.is_some() {
            return Err(XpmError::Policy(format!(
                "XPM_KERNEL_POLICY points to missing file {}",
                path.display()
            )));
        } else {
            Self::builtin()
        };

        let override_dir = std::env::var_os("XPM_KERNEL_POLICY_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_OVERRIDE_DIR));
        policy.apply_overlays(&override_dir)?;
        policy.validate()?;
        Ok(policy)
    }

    /// Load the installed policy for an alternative root.
    ///
    /// This is the root-aware counterpart of [`KernelPolicy::load_system`],
    /// used by `xpm kavrion` diagnostics and tests. Explicit environment
    /// overrides still win. When neither the policy file nor an explicit
    /// override exists, the built-in safety floor is returned.
    pub fn load_with_root(root: &Path) -> XpmResult<LoadedPolicy> {
        let explicit = std::env::var_os("XPM_KERNEL_POLICY");
        let path = explicit
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(|| Self::default_path(root));

        let (mut policy, builtin) = if path.exists() {
            (Self::load(&path)?, false)
        } else if explicit.is_some() {
            return Err(XpmError::Policy(format!(
                "XPM_KERNEL_POLICY points to missing file {}",
                path.display()
            )));
        } else {
            (Self::builtin(), true)
        };

        let override_dir = std::env::var_os("XPM_KERNEL_POLICY_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| Self::override_dir(root));
        policy.apply_overlays(&override_dir)?;
        policy.validate()?;
        Ok(LoadedPolicy {
            policy,
            path,
            override_dir,
            builtin,
        })
    }

    /// Default policy path inside `root`.
    pub fn default_path(root: &Path) -> PathBuf {
        rooted(root, DEFAULT_POLICY_PATH)
    }

    /// Local override directory inside `root`.
    pub fn override_dir(root: &Path) -> PathBuf {
        rooted(root, DEFAULT_OVERRIDE_DIR)
    }

    /// Active profile file inside `root`.
    pub fn profile_path(root: &Path) -> PathBuf {
        rooted(root, DEFAULT_PROFILE_PATH)
    }

    /// Safety floor used when the policy package is absent. It cannot be
    /// weakened by local files.
    pub fn builtin() -> Self {
        Self {
            schema: SCHEMA_VERSION,
            name: "kavrion-kernel-policy".to_string(),
            version: "builtin".to_string(),
            defaults: Defaults {
                profile: PROFILE_KAVRION.to_string(),
                require_policy: false,
            },
            kernel: KernelSection::default(),
            profiles: BTreeMap::from([
                (PROFILE_KAVRION.to_string(), Profile::default()),
                (
                    PROFILE_ARCH_COMPAT.to_string(),
                    Profile {
                        arch_repositories: true,
                        linux_headers: "deny-unless-forced".to_string(),
                        ..Profile::default()
                    },
                ),
            ]),
            rules: vec![Rule {
                id: "builtin-block-arch-kernels".to_string(),
                action: "block".to_string(),
                reason: "Kavrion uses kavrion-kernel; install Arch kernels only with --force"
                    .to_string(),
                packages: vec![
                    "linux".to_string(),
                    "linux-lts".to_string(),
                    "linux-zen".to_string(),
                    "linux-hardened".to_string(),
                    "linux-headers".to_string(),
                    "linux-tools".to_string(),
                ],
                patterns: vec!["linux-*".to_string(), "linux[0-9]*".to_string()],
                exceptions: vec![
                    "linux-api-headers".to_string(),
                    "linux-firmware".to_string(),
                    "linux-firmware-*".to_string(),
                ],
                ..Rule::default()
            }],
            hooks: Hooks::default(),
            actions: Vec::new(),
        }
    }

    pub fn validate(&self) -> XpmResult<()> {
        if self.schema != SCHEMA_VERSION {
            return Err(XpmError::Policy(format!(
                "unsupported policy schema {} (xpm supports {SCHEMA_VERSION})",
                self.schema
            )));
        }
        if self.name != "kavrion-kernel-policy" {
            return Err(XpmError::Policy(
                "policy name must be kavrion-kernel-policy".to_string(),
            ));
        }
        if self.kernel.provider.is_empty() {
            return Err(XpmError::Policy("kernel.provider is empty".to_string()));
        }
        if !self
            .kernel
            .provider_provides
            .iter()
            .any(|provide| provide == "linux")
        {
            return Err(XpmError::Policy(
                "kernel.provider_provides must include linux".to_string(),
            ));
        }
        if self.profiles.is_empty() {
            return Err(XpmError::Policy("no profiles defined".to_string()));
        }
        for name in [PROFILE_KAVRION, PROFILE_ARCH_COMPAT] {
            if !self.profiles.contains_key(name) {
                return Err(XpmError::Policy(format!("missing profile {name}")));
            }
        }
        if !self.profiles.contains_key(&self.defaults.profile) {
            return Err(XpmError::Policy(format!(
                "defaults.profile {} is not defined",
                self.defaults.profile
            )));
        }

        let mut ids = HashSet::new();
        for rule in &self.rules {
            if rule.id.is_empty() {
                return Err(XpmError::Policy("rule with empty id".to_string()));
            }
            if !ids.insert(rule.id.clone()) {
                return Err(XpmError::Policy(format!("duplicate rule id {}", rule.id)));
            }
            if !RULE_ACTIONS.contains(&rule.action.as_str()) {
                return Err(XpmError::Policy(format!(
                    "rule {} has unknown action {}",
                    rule.id, rule.action
                )));
            }
            for profile in &rule.profiles {
                if !self.profiles.contains_key(profile) {
                    return Err(XpmError::Policy(format!(
                        "rule {} references unknown profile {}",
                        rule.id, profile
                    )));
                }
            }
            for pattern in rule
                .patterns
                .iter()
                .chain(rule.exceptions.iter())
                .chain(rule.repos.iter())
            {
                if pattern.contains("**") {
                    return Err(XpmError::Policy(format!(
                        "rule {}: '**' is not allowed in pattern {}",
                        rule.id, pattern
                    )));
                }
                glob::Pattern::new(pattern).map_err(|e| {
                    XpmError::Policy(format!(
                        "rule {}: invalid pattern {}: {e}",
                        rule.id, pattern
                    ))
                })?;
            }
            if matches!(rule.action.as_str(), "require" | "map") && rule.provider.is_none() {
                return Err(XpmError::Policy(format!(
                    "rule {}: {} needs a provider",
                    rule.id, rule.action
                )));
            }
        }

        for action in &self.actions {
            if action.package.is_empty() {
                return Err(XpmError::Policy("action with empty package".to_string()));
            }
            if !HOOK_ACTIONS.contains(&action.action.as_str()) {
                return Err(XpmError::Policy(format!(
                    "unknown package action {}",
                    action.action
                )));
            }
            for operation in &action.operations {
                if !OPERATIONS.contains(&operation.as_str()) {
                    return Err(XpmError::Policy(format!(
                        "action {} has invalid operation {}",
                        action.action, operation
                    )));
                }
            }
        }

        for target in &self.hooks.deny_targets {
            glob::Pattern::new(target)
                .map_err(|e| XpmError::Policy(format!("invalid hook target {target}: {e}")))?;
        }

        Ok(())
    }

    pub fn apply_overlays(&mut self, dir: &Path) -> XpmResult<()> {
        if !dir.exists() {
            return Ok(());
        }
        let mut entries: Vec<PathBuf> = fs::read_dir(dir)
            .map_err(|e| XpmError::Policy(format!("cannot read {}: {e}", dir.display())))?
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
            .collect();
        entries.sort();

        for path in entries {
            let text = fs::read_to_string(&path).map_err(|e| {
                XpmError::Policy(format!("cannot read overlay {}: {e}", path.display()))
            })?;
            let overlay: PolicyOverlay = toml::from_str(&text).map_err(|e| {
                XpmError::Policy(format!("invalid overlay {}: {e}", path.display()))
            })?;
            self.rules.extend(overlay.rules);
            if let Some(hooks) = overlay.hooks {
                self.hooks.deny_targets.extend(hooks.deny_targets);
                self.hooks.deny_commands.extend(hooks.deny_commands);
                self.hooks.skip_scriptlets.extend(hooks.skip_scriptlets);
            }
            self.actions.extend(overlay.actions);
        }
        Ok(())
    }

    pub fn active_profile(&self) -> XpmResult<String> {
        self.active_profile_at(Path::new("/"))
    }

    /// Resolve the active profile for an alternative root.
    ///
    /// `XPM_KAVRION_PROFILE` wins, then `<root>/etc/kavrion/profile`, then
    /// `defaults.profile`. An unknown profile is an error, never a fallback.
    pub fn active_profile_at(&self, root: &Path) -> XpmResult<String> {
        if let Ok(value) = std::env::var("XPM_KAVRION_PROFILE") {
            return self.validate_profile_name(value.trim());
        }
        if let Ok(text) = fs::read_to_string(Self::profile_path(root)) {
            if let Some(line) = text.lines().map(str::trim).find(|line| !line.is_empty()) {
                return self.validate_profile_name(line);
            }
        }
        Ok(self.defaults.profile.clone())
    }

    fn validate_profile_name(&self, name: &str) -> XpmResult<String> {
        if self.profiles.contains_key(name) {
            Ok(name.to_string())
        } else {
            Err(XpmError::Policy(format!("unknown profile {name}")))
        }
    }

    pub fn profile(&self, name: &str) -> XpmResult<&Profile> {
        self.profiles
            .get(name)
            .ok_or_else(|| XpmError::Policy(format!("unknown profile {name}")))
    }

    /// True when `name` is one of the virtual packages provided by the
    /// configured kernel provider (normally `linux`).
    pub fn kernel_provides(&self, name: &str) -> bool {
        self.kernel
            .provider_provides
            .iter()
            .any(|provide| provide == name)
    }

    /// Check explicit CLI requirements before dependency resolution.
    pub fn check_requirements(
        &self,
        profile: &str,
        specs: &[String],
        force: bool,
    ) -> XpmResult<Vec<String>> {
        self.check_requirements_with_assumed(profile, specs, &[], force)
    }

    /// Like [`KernelPolicy::check_requirements`], but aware of
    /// `--assume-installed` candidates so an explicit versioned `linux`
    /// request can be satisfied without installing an Arch kernel.
    pub fn check_requirements_with_assumed(
        &self,
        profile: &str,
        specs: &[String],
        assumed: &[PackageCandidate],
        force: bool,
    ) -> XpmResult<Vec<String>> {
        let mut warnings = Vec::new();
        for spec in specs {
            let Ok(requirement) = Requirement::parse(spec) else {
                continue;
            };
            if self.kernel_provides("linux") && requirement.name == "linux" {
                if let (Some(op), Some(version)) = (requirement.op, requirement.version.as_ref()) {
                    let constraint = DepConstraint {
                        name: requirement.name.clone(),
                        op: Some(op),
                        version: Some(version.clone()),
                    };
                    let satisfied = assumed.iter().any(|candidate| {
                        candidate.name == "linux" && constraint.matches(&candidate.version)
                    });
                    if satisfied {
                        // The request is met by --assume-installed; nothing is
                        // installed, so the package block does not apply.
                        continue;
                    }
                    let detail = format!(
                        "blocked by policy: versioned kernel request '{}' cannot be satisfied by {}: it provides 'linux' without a version",
                        requirement.display(),
                        self.kernel.provider
                    );
                    if force {
                        warnings.push(format!(
                            "{detail}; --force resolves the request against an Arch Linux kernel instead"
                        ));
                    } else {
                        return Err(XpmError::Policy(format!(
                            "{detail}. Use --assume-installed linux=<version> to satisfy the constraint, or --force to install an Arch Linux kernel instead."
                        )));
                    }
                }
            }
            for rule in &self.rules {
                if !rule.applies_to_profile(profile) || !rule.matches_name(&requirement.name) {
                    continue;
                }
                match rule.action.as_str() {
                    "deny" => {
                        return Err(XpmError::Policy(format!(
                            "{} is denied by policy rule {}: {}",
                            requirement.name, rule.id, rule.reason
                        )));
                    }
                    "block" => {
                        if force {
                            warnings.push(format!(
                                "policy rule {} overridden by --force for {}: {}",
                                rule.id, requirement.name, rule.reason
                            ));
                        } else {
                            return Err(XpmError::Policy(format!(
                                "{} is blocked by policy rule {}: {} (use --force to override)",
                                requirement.name, rule.id, rule.reason
                            )));
                        }
                    }
                    "warn" => warnings.push(format!(
                        "policy rule {} for {}: {}",
                        rule.id, requirement.name, rule.reason
                    )),
                    _ => {}
                }
            }
        }
        Ok(warnings)
    }

    /// Diagnose versioned `linux` dependencies declared directly by the
    /// packages the user asked for.
    ///
    /// The provider only advertises `linux` without a version, so a
    /// `linux>=6.0` dependency cannot be solved by it. This check runs before
    /// the SAT solver and names the declaring package instead of returning a
    /// generic conflict. Deeper transitive dependencies are still left to the
    /// resolver and are documented as a limitation.
    pub fn check_direct_versioned_linux_dependencies(
        &self,
        packages: &[(String, Vec<String>)],
        assumed: &[PackageCandidate],
        force: bool,
    ) -> XpmResult<Vec<String>> {
        if !self.kernel_provides("linux") {
            return Ok(Vec::new());
        }
        let mut warnings = Vec::new();
        for (declarer, depends) in packages {
            for spec in depends {
                let dependency = DepConstraint::parse(spec);
                if dependency.name != "linux" || dependency.op.is_none() {
                    continue;
                }
                let satisfied = assumed.iter().any(|candidate| {
                    candidate.name == "linux" && dependency.matches(&candidate.version)
                });
                if satisfied {
                    continue;
                }
                let detail = format!(
                    "blocked by policy: {} declares the versioned dependency '{}'; {} only provides 'linux' without a version",
                    declarer, dependency, self.kernel.provider
                );
                if force {
                    warnings.push(format!(
                        "{detail}; --force resolves it against an Arch Linux kernel"
                    ));
                } else {
                    return Err(XpmError::Policy(format!(
                        "{detail}. Use --assume-installed linux=<version> to satisfy the constraint, or --force to install an Arch Linux kernel instead. Versioned kernel dependencies of transitive packages are only reported by the resolver."
                    )));
                }
            }
        }
        Ok(warnings)
    }

    /// Packages protected by `protect` rules for the active profile.
    pub fn protected_packages(&self, profile: &str) -> Vec<String> {
        let mut names = Vec::new();
        for rule in &self.rules {
            if rule.action != "protect" || !rule.applies_to_profile(profile) {
                continue;
            }
            for package in &rule.packages {
                if !rule
                    .exceptions
                    .iter()
                    .any(|exception| glob_match(exception, package))
                {
                    names.push(package.clone());
                }
            }
        }
        names.sort();
        names.dedup();
        names
    }

    /// Names of Arch kernel packages blocked by `block`/`deny` rules for the
    /// active profile, including `kernel.provider_conflicts`.
    pub fn blocked_kernels(&self, profile: &str) -> Vec<String> {
        let mut names = self.kernel.provider_conflicts.clone();
        for rule in &self.rules {
            if !matches!(rule.action.as_str(), "block" | "deny")
                || !rule.applies_to_profile(profile)
            {
                continue;
            }
            for package in &rule.packages {
                if !package.starts_with("linux") {
                    continue;
                }
                if rule
                    .exceptions
                    .iter()
                    .any(|exception| glob_match(exception, package))
                {
                    continue;
                }
                names.push(package.clone());
            }
        }
        names.sort();
        names.dedup();
        names
    }

    /// Kernel name patterns blocked by `block`/`deny` rules.
    pub fn blocked_kernel_patterns(&self, profile: &str) -> Vec<String> {
        let mut patterns = Vec::new();
        for rule in &self.rules {
            if !matches!(rule.action.as_str(), "block" | "deny")
                || !rule.applies_to_profile(profile)
            {
                continue;
            }
            for pattern in &rule.patterns {
                if pattern.starts_with("linux") {
                    patterns.push(pattern.clone());
                }
            }
        }
        patterns.sort();
        patterns.dedup();
        patterns
    }

    /// Check removals (or replacements that remove a package) before the
    /// transaction. `deny` always aborts; `protect` requires `--force`.
    pub fn check_removals(
        &self,
        profile: &str,
        names: &[String],
        force: bool,
    ) -> XpmResult<Vec<String>> {
        let mut warnings = Vec::new();
        for name in names {
            for rule in &self.rules {
                if !rule.applies_to_profile(profile) || !rule.matches_name(name) {
                    continue;
                }
                match rule.action.as_str() {
                    "deny" => {
                        return Err(XpmError::Policy(format!(
                            "{} is denied by policy rule {}: {}",
                            name, rule.id, rule.reason
                        )));
                    }
                    "protect" => {
                        if force {
                            warnings.push(format!(
                                "policy rule {} overridden by --force for removal of {}: {}",
                                rule.id, name, rule.reason
                            ));
                        } else {
                            return Err(XpmError::Policy(format!(
                                "{} is protected by policy rule {}: {} (use --force to override)",
                                name, rule.id, rule.reason
                            )));
                        }
                    }
                    "warn" => warnings.push(format!(
                        "policy rule {} for removal of {}: {}",
                        rule.id, name, rule.reason
                    )),
                    _ => {}
                }
            }
        }
        Ok(warnings)
    }

    /// Check the resolved plan. `plan` entries are
    /// `(candidate, explicit, already_installed)`.
    pub fn check_plan(
        &self,
        profile: &str,
        plan: &[(PackageCandidate, bool, bool)],
        force: bool,
    ) -> XpmResult<Vec<String>> {
        self.check_plan_with_assumed(profile, plan, &[], force)
    }

    /// Like [`KernelPolicy::check_plan`], treating `--assume-installed`
    /// candidates as available. This lets a versioned `linux` dependency be
    /// satisfied explicitly without requiring the Kavrion provider, while
    /// still enforcing every other rule.
    pub fn check_plan_with_assumed(
        &self,
        profile: &str,
        plan: &[(PackageCandidate, bool, bool)],
        assumed: &[PackageCandidate],
        force: bool,
    ) -> XpmResult<Vec<String>> {
        let mut warnings = Vec::new();

        for (candidate, _, installed) in plan {
            if *installed {
                continue;
            }
            for rule in &self.rules {
                if !rule.applies_to_profile(profile) || !rule.matches_candidate(candidate) {
                    continue;
                }
                match rule.action.as_str() {
                    "deny" => {
                        return Err(XpmError::Policy(format!(
                            "{} is denied by policy rule {}: {}",
                            candidate.name, rule.id, rule.reason
                        )));
                    }
                    "block" => {
                        if force {
                            warnings.push(format!(
                                "policy rule {} overridden by --force for {}: {}",
                                rule.id, candidate.name, rule.reason
                            ));
                        } else {
                            return Err(XpmError::Policy(format!(
                                "{} is blocked by policy rule {}: {} (use --force to override)",
                                candidate.name, rule.id, rule.reason
                            )));
                        }
                    }
                    "warn" => warnings.push(format!(
                        "policy rule {} for {}: {}",
                        rule.id, candidate.name, rule.reason
                    )),
                    _ => {}
                }
            }
        }

        for rule in &self.rules {
            if rule.action != "require" || !rule.applies_to_profile(profile) {
                continue;
            }
            let Some(required_provider) = rule.provider.as_deref() else {
                continue;
            };
            let needed = plan.iter().any(|(candidate, _, _)| {
                candidate.depends.iter().any(|dep| {
                    rule.depends.iter().any(|name| name == &dep.name)
                        && !assumed
                            .iter()
                            .any(|assumed| candidate_satisfies(assumed, &dep.name))
                })
            });
            if !needed {
                continue;
            }
            let exists = |candidate: &PackageCandidate| {
                candidate_satisfies(candidate, required_provider)
                    || rule
                        .depends
                        .iter()
                        .any(|dependency| candidate_satisfies(candidate, dependency))
            };
            let satisfying = plan.iter().any(|(candidate, _, _)| exists(candidate))
                || assumed.iter().any(exists);
            if !satisfying {
                return Err(XpmError::Policy(format!(
                    "policy rule {}: dependencies [{}] need {}: {}",
                    rule.id,
                    rule.depends.join(", "),
                    required_provider,
                    rule.reason
                )));
            }
        }

        Ok(warnings)
    }

    /// Whether a candidate with this name may enter the resolver pool.
    ///
    /// `deny` always removes the candidate. `block` removes it unless
    /// `--force` was given, so a blocked `linux` cannot shadow
    /// `kavrion-kernel` through `provides`.
    pub fn candidate_allowed(&self, profile: &str, name: &str, force: bool) -> bool {
        for rule in &self.rules {
            if !rule.applies_to_profile(profile) || !rule.matches_name(name) {
                continue;
            }
            match rule.action.as_str() {
                "deny" => return false,
                "block" if !force => return false,
                _ => {}
            }
        }
        true
    }

    pub fn action_for(&self, package: &str, operation: &str) -> Option<&Action> {
        self.actions.iter().find(|action| {
            glob_match(&action.package, package)
                && (action.operations.is_empty()
                    || action.operations.iter().any(|op| op == operation))
        })
    }

    pub fn hook_denied(&self, target: Option<&str>, command: Option<&str>) -> Option<String> {
        if let Some(command) = command {
            if self
                .hooks
                .deny_commands
                .iter()
                .any(|denied| denied == command)
            {
                return Some(format!("hook command {command} is denied by policy"));
            }
        }
        if let Some(target) = target {
            for denied in &self.hooks.deny_targets {
                if glob_match(denied, target) {
                    return Some(format!("hook target {target} is denied by policy"));
                }
            }
        }
        None
    }

    pub fn scriptlet_skipped(&self, package: &str) -> bool {
        self.hooks
            .skip_scriptlets
            .iter()
            .any(|pattern| glob_match(pattern, package))
    }
}

impl Rule {
    fn applies_to_profile(&self, profile: &str) -> bool {
        self.profiles.is_empty() || self.profiles.iter().any(|name| name == profile)
    }

    fn matches_name(&self, name: &str) -> bool {
        if self
            .exceptions
            .iter()
            .any(|pattern| glob_match(pattern, name))
        {
            return false;
        }
        self.packages.iter().any(|package| package == name)
            || self
                .patterns
                .iter()
                .any(|pattern| glob_match(pattern, name))
    }

    fn matches_candidate(&self, candidate: &PackageCandidate) -> bool {
        if self.matches_name(&candidate.name) {
            return true;
        }
        if !self.provides.is_empty()
            && candidate
                .provides
                .iter()
                .any(|provide| self.provides.iter().any(|name| name == &provide.name))
        {
            return true;
        }
        if !self.depends.is_empty()
            && candidate
                .depends
                .iter()
                .any(|dep| self.depends.iter().any(|name| name == &dep.name))
        {
            return true;
        }
        if !self.repos.is_empty()
            && candidate
                .repo
                .as_deref()
                .is_some_and(|repo| self.repos.iter().any(|name| name == repo))
        {
            return true;
        }
        false
    }
}

/// Whether a candidate supplies a package/dependency name directly or
/// through `provides`.
fn candidate_satisfies(candidate: &PackageCandidate, name: &str) -> bool {
    candidate.name == name
        || candidate
            .provides
            .iter()
            .any(|provide| provide.name == name)
}

/// Joins an absolute default path under a filesystem root.
fn rooted(root: &Path, absolute: &str) -> PathBuf {
    if root == Path::new("/") {
        PathBuf::from(absolute)
    } else {
        root.join(absolute.trim_start_matches('/'))
    }
}

fn glob_match(pattern: &str, value: &str) -> bool {
    glob::Pattern::new(pattern)
        .map(|pattern| pattern.matches(value))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests;
