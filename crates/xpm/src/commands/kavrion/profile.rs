//! `xpm kavrion profile` — query or atomically change the active profile.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde_json::json;

use super::{load_policy, print_json};
use xpm_core::kavrion_modules::write_atomic;
use xpm_core::kernel_policy::KernelPolicy;
use xpm_core::XpmConfig;

pub(super) fn run(config: &XpmConfig, name: Option<&str>, dry_run: bool, json: bool) -> Result<()> {
    let root = &config.options.root_dir;
    let loaded = load_policy(root)?;
    let policy = &loaded.policy;
    let path = KernelPolicy::profile_path(root);
    let environment_override = std::env::var("XPM_KAVRION_PROFILE").ok();

    let Some(name) = name else {
        let active = policy
            .active_profile_at(root)
            .context("kernel policy profile")?;
        let current = read_profile(&path);
        if json {
            print_json(&json!({
                "profile": active,
                "path": path,
                "exists": current.is_some(),
                "environment_override": environment_override,
                "profiles": policy.profiles.keys().collect::<Vec<_>>(),
            }))?;
        } else {
            println!("Active Kavrion profile: {active}");
            println!("Profile file: {}", path.display());
            if environment_override.is_some() {
                println!(
                    ":: XPM_KAVRION_PROFILE overrides the file; unset it to use the stored profile"
                );
            }
        }
        return Ok(());
    };

    if !policy.profiles.contains_key(name) {
        let available = policy
            .profiles
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        anyhow::bail!("unknown Kavrion profile '{name}' (available: {available})");
    }
    let current = read_profile(&path);
    let changed = current.as_deref() != Some(name);

    if dry_run {
        if json {
            print_json(&json!({
                "profile": name,
                "path": path,
                "changed": changed,
                "dry_run": true,
                "written": false,
            }))?;
        } else if changed {
            println!(
                ":: Would write Kavrion profile '{name}' to {} (dry run)",
                path.display()
            );
        } else {
            println!(
                ":: Kavrion profile '{name}' is already active at {} (dry run)",
                path.display()
            );
        }
        return Ok(());
    }

    // SAFETY: geteuid has no preconditions and cannot fail.
    if root == Path::new("/") && unsafe { libc::geteuid() } != 0 {
        anyhow::bail!("changing the Kavrion profile requires root; use --root for a test root");
    }

    if changed {
        let contents = format!("{name}\n");
        write_atomic(&path, contents.as_bytes())
            .with_context(|| format!("failed to write {}", path.display()))?;
    }

    if json {
        print_json(&json!({
            "profile": name,
            "path": path,
            "changed": changed,
            "dry_run": false,
            "written": changed,
        }))?;
    } else if changed {
        println!(":: Kavrion profile set to '{name}' ({})", path.display());
    } else {
        println!(
            ":: Kavrion profile '{name}' is already active ({})",
            path.display()
        );
    }
    if environment_override.is_some() {
        println!(":: note: XPM_KAVRION_PROFILE is set and still overrides the stored profile");
    }
    Ok(())
}

fn read_profile(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok().and_then(|text| {
        text.lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .map(str::to_string)
    })
}
