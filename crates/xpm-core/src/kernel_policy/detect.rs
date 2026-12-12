//! Kavrion opt-in detection.
//!
//! Upstream `xpm` must behave as a generic package manager unless the system
//! explicitly opted into Kavrion. The policy engine is therefore only loaded
//! when one of these is true:
//!
//! 1. `XPM_KAVRION=1` forces it on (and `XPM_KAVRION=0` forces it off).
//! 2. `XPM_KERNEL_POLICY` or `XPM_KAVRION_PROFILE` is defined.
//! 3. `<root>/etc/kavrion/profile` exists.
//! 4. `<root>/usr/share/kavrion/kernel-policy/policy.toml` exists.
//!
//! Detection is pure with respect to the root: paths are always resolved
//! under `root`, never against the host `/`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::error::{XpmError, XpmResult};
use crate::resolver::PackageCandidate;

use super::KernelPolicy;

/// Environment variable that forces Kavrion mode on (`1`) or off (`0`).
pub const KAVRION_ENV: &str = "XPM_KAVRION";
/// Explicit policy file override; defining it enables Kavrion mode.
pub const KERNEL_POLICY_ENV: &str = "XPM_KERNEL_POLICY";
/// Explicit profile override; defining it enables Kavrion mode.
pub const KAVRION_PROFILE_ENV: &str = "XPM_KAVRION_PROFILE";

/// Whether Kavrion integration is active for a root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KavrionMode {
    Enabled,
    Disabled,
}

/// Why Kavrion mode is enabled or disabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KavrionActivation {
    /// `XPM_KAVRION=1`.
    ForcedOn,
    /// `XPM_KAVRION=0`.
    ForcedOff,
    /// `<root>/etc/kavrion/profile` exists.
    ProfileFile,
    /// `<root>/usr/share/kavrion/kernel-policy/policy.toml` exists.
    PolicyFile,
    /// `XPM_KERNEL_POLICY` is defined.
    KernelPolicyEnv,
    /// `XPM_KAVRION_PROFILE` is defined.
    ProfileEnv,
    /// Nothing enabled Kavrion mode.
    Absent,
}

impl KavrionActivation {
    /// Stable, machine-readable name used by `xpm kavrion status --json`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ForcedOn => "forced-on",
            Self::ForcedOff => "forced-off",
            Self::ProfileFile => "profile-file",
            Self::PolicyFile => "policy-file",
            Self::KernelPolicyEnv => "kernel-policy-env",
            Self::ProfileEnv => "profile-env",
            Self::Absent => "absent",
        }
    }
}

/// Result of Kavrion mode detection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KavrionDetection {
    pub mode: KavrionMode,
    pub activation: KavrionActivation,
}

impl KavrionDetection {
    /// Detect Kavrion mode from the process environment and `root`.
    pub fn detect(root: &Path) -> XpmResult<Self> {
        Self::detect_with(root, &KavrionEnv::from_process())
    }

    /// Detect Kavrion mode with an explicit environment snapshot.
    ///
    /// This is the testable form of [`KavrionDetection::detect`].
    pub fn detect_with(root: &Path, env: &KavrionEnv) -> XpmResult<Self> {
        if let Some(force) = env.force.as_deref() {
            let value = force.to_str().map(str::trim).ok_or_else(|| {
                XpmError::Policy(format!(
                    "{KAVRION_ENV} must be 0 or 1, got a non-UTF-8 value"
                ))
            })?;
            return match value {
                "1" => Ok(Self {
                    mode: KavrionMode::Enabled,
                    activation: KavrionActivation::ForcedOn,
                }),
                "0" => Ok(Self {
                    mode: KavrionMode::Disabled,
                    activation: KavrionActivation::ForcedOff,
                }),
                other => Err(XpmError::Policy(format!(
                    "{KAVRION_ENV} must be 0 or 1, got {other:?}"
                ))),
            };
        }

        if env.kernel_policy.is_some() {
            return Ok(Self::enabled_via(KavrionActivation::KernelPolicyEnv));
        }
        if env.profile.is_some() {
            return Ok(Self::enabled_via(KavrionActivation::ProfileEnv));
        }
        if KernelPolicy::profile_path(root).is_file() {
            return Ok(Self::enabled_via(KavrionActivation::ProfileFile));
        }
        if KernelPolicy::default_path(root).is_file() {
            return Ok(Self::enabled_via(KavrionActivation::PolicyFile));
        }
        Ok(Self {
            mode: KavrionMode::Disabled,
            activation: KavrionActivation::Absent,
        })
    }

    fn enabled_via(activation: KavrionActivation) -> Self {
        Self {
            mode: KavrionMode::Enabled,
            activation,
        }
    }

    /// True when Kavrion integration must be applied.
    pub fn enabled(&self) -> bool {
        self.mode == KavrionMode::Enabled
    }
}

/// Environment snapshot used by [`KavrionDetection`].
#[derive(Debug, Clone, Default)]
pub struct KavrionEnv {
    pub force: Option<OsString>,
    pub kernel_policy: Option<OsString>,
    pub profile: Option<OsString>,
}

impl KavrionEnv {
    /// Capture the process environment.
    pub fn from_process() -> Self {
        Self {
            force: std::env::var_os(KAVRION_ENV),
            kernel_policy: std::env::var_os(KERNEL_POLICY_ENV),
            profile: std::env::var_os(KAVRION_PROFILE_ENV),
        }
    }
}

/// A policy that is active for a transaction, with its resolved profile.
///
/// [`ActiveKernelPolicy::load`] returns `None` when Kavrion mode is disabled;
/// callers then take the generic upstream path (no policy loading, candidate
/// filtering, scriptlet/hook skipping or post-commit actions).
#[derive(Debug, Clone)]
pub struct ActiveKernelPolicy {
    pub policy: Arc<KernelPolicy>,
    pub path: PathBuf,
    pub override_dir: PathBuf,
    pub builtin: bool,
    pub profile: String,
    pub detection: KavrionDetection,
}

impl ActiveKernelPolicy {
    /// Load the policy for `root` only when Kavrion mode is enabled.
    pub fn load(root: &Path) -> XpmResult<Option<Self>> {
        let detection = KavrionDetection::detect(root)?;
        if !detection.enabled() {
            return Ok(None);
        }

        let loaded = KernelPolicy::load_with_root(root)?;
        let profile = loaded.policy.active_profile_at(root)?;
        Ok(Some(Self {
            policy: Arc::new(loaded.policy),
            path: loaded.path,
            override_dir: loaded.override_dir,
            builtin: loaded.builtin,
            profile,
            detection,
        }))
    }

    /// Whether a candidate with this name may enter the resolver pool.
    pub fn candidate_allowed(&self, name: &str, force: bool) -> bool {
        self.policy.candidate_allowed(&self.profile, name, force)
    }

    /// Check explicit CLI requirements before resolution.
    pub fn check_requirements(&self, specs: &[String], force: bool) -> XpmResult<Vec<String>> {
        self.policy.check_requirements(&self.profile, specs, force)
    }

    /// Check explicit CLI requirements honoring `--assume-installed`.
    pub fn check_requirements_with_assumed(
        &self,
        specs: &[String],
        assumed: &[PackageCandidate],
        force: bool,
    ) -> XpmResult<Vec<String>> {
        self.policy
            .check_requirements_with_assumed(&self.profile, specs, assumed, force)
    }

    /// Diagnose directly requested versioned `linux` dependencies.
    pub fn check_direct_versioned_linux_dependencies(
        &self,
        packages: &[(String, Vec<String>)],
        assumed: &[PackageCandidate],
        force: bool,
    ) -> XpmResult<Vec<String>> {
        self.policy
            .check_direct_versioned_linux_dependencies(packages, assumed, force)
    }

    /// Check the resolved plan honoring `--assume-installed`.
    pub fn check_plan_with_assumed(
        &self,
        plan: &[(PackageCandidate, bool, bool)],
        assumed: &[PackageCandidate],
        force: bool,
    ) -> XpmResult<Vec<String>> {
        self.policy
            .check_plan_with_assumed(&self.profile, plan, assumed, force)
    }

    /// Check removals and replacements that remove a package.
    pub fn check_removals(&self, names: &[String], force: bool) -> XpmResult<Vec<String>> {
        self.policy.check_removals(&self.profile, names, force)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn env(force: Option<&str>, kernel_policy: Option<&str>, profile: Option<&str>) -> KavrionEnv {
        KavrionEnv {
            force: force.map(OsString::from),
            kernel_policy: kernel_policy.map(OsString::from),
            profile: profile.map(OsString::from),
        }
    }

    #[test]
    fn absent_configuration_disables_kavrion() {
        let dir = tempfile::tempdir().expect("tempdir");
        let detection =
            KavrionDetection::detect_with(dir.path(), &env(None, None, None)).expect("detect");
        assert!(!detection.enabled());
        assert_eq!(detection.activation, KavrionActivation::Absent);
    }

    #[test]
    fn forced_values_win_over_files_and_environment() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(dir.path().join("etc/kavrion")).expect("profile dir");
        fs::write(dir.path().join("etc/kavrion/profile"), "kavrion\n").expect("profile");

        let off = KavrionDetection::detect_with(
            dir.path(),
            &env(Some("0"), Some("/tmp/policy.toml"), Some("kavrion")),
        )
        .expect("detect off");
        assert!(!off.enabled());
        assert_eq!(off.activation, KavrionActivation::ForcedOff);

        let on = KavrionDetection::detect_with(dir.path(), &env(Some("1"), None, None))
            .expect("detect on");
        assert!(on.enabled());
        assert_eq!(on.activation, KavrionActivation::ForcedOn);
    }

    #[test]
    fn root_files_enable_kavrion() {
        let profile_root = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(profile_root.path().join("etc/kavrion")).expect("profile dir");
        fs::write(profile_root.path().join("etc/kavrion/profile"), "kavrion\n").expect("profile");
        let profile = KavrionDetection::detect_with(profile_root.path(), &env(None, None, None))
            .expect("detect profile");
        assert!(profile.enabled());
        assert_eq!(profile.activation, KavrionActivation::ProfileFile);

        let policy_root = tempfile::tempdir().expect("tempdir");
        let policy_dir = policy_root.path().join("usr/share/kavrion/kernel-policy");
        fs::create_dir_all(&policy_dir).expect("policy dir");
        fs::write(policy_dir.join("policy.toml"), "schema = 1\n").expect("policy");
        let policy = KavrionDetection::detect_with(policy_root.path(), &env(None, None, None))
            .expect("detect policy");
        assert!(policy.enabled());
        assert_eq!(policy.activation, KavrionActivation::PolicyFile);
    }

    #[test]
    fn environment_overrides_enable_kavrion() {
        let dir = tempfile::tempdir().expect("tempdir");
        let kernel = KavrionDetection::detect_with(
            dir.path(),
            &env(None, Some("/tmp/policy.toml"), Some("kavrion")),
        )
        .expect("detect kernel policy env");
        assert!(kernel.enabled());
        assert_eq!(kernel.activation, KavrionActivation::KernelPolicyEnv);

        let profile =
            KavrionDetection::detect_with(dir.path(), &env(None, None, Some("arch-compat")))
                .expect("detect profile env");
        assert!(profile.enabled());
        assert_eq!(profile.activation, KavrionActivation::ProfileEnv);
    }

    #[test]
    fn invalid_force_value_is_an_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        let error = KavrionDetection::detect_with(dir.path(), &env(Some("yes"), None, None))
            .expect_err("invalid XPM_KAVRION must fail");
        assert!(error.to_string().contains("XPM_KAVRION must be 0 or 1"));
    }
}
