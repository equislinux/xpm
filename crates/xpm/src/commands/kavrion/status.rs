//! `xpm kavrion status` — one read-only view of the Kavrion setup.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde_json::json;

use super::print_json;
use xpm_core::kavrion_modules;
use xpm_core::kernel_policy::{KavrionDetection, KernelPolicy, LoadedPolicy};
use xpm_core::local_db;
use xpm_core::repo_db::parse_sync_db_cached;
use xpm_core::resolver::Version;
use xpm_core::XpmConfig;

pub(super) fn run(config: &XpmConfig, json: bool) -> Result<()> {
    let root = &config.options.root_dir;
    let detection = KavrionDetection::detect(root).context("failed to detect Kavrion mode")?;
    let enabled = detection.enabled();
    let loaded = if enabled {
        KernelPolicy::load_with_root(root)
    } else {
        // Disabled mode is diagnostic only: show the embedded floor as a
        // reference, never as something a transaction would apply.
        Ok(LoadedPolicy {
            policy: KernelPolicy::builtin(),
            path: KernelPolicy::default_path(root),
            override_dir: KernelPolicy::override_dir(root),
            builtin: true,
        })
    };

    let policy_path = loaded
        .as_ref()
        .map(|loaded| loaded.path.clone())
        .unwrap_or_else(|_| KernelPolicy::default_path(root));
    let policy_source = loaded
        .as_ref()
        .map(|loaded| if loaded.builtin { "builtin" } else { "file" })
        .unwrap_or("invalid");

    let (profile, profile_error) = match &loaded {
        Ok(loaded) => match loaded.policy.active_profile_at(root) {
            Ok(profile) => (Some(profile), None),
            Err(error) => (None, Some(format!("{error:#}"))),
        },
        Err(_) => (raw_profile(root), None),
    };

    let provider_name = loaded
        .as_ref()
        .map(|loaded| loaded.policy.kernel.provider.clone())
        .unwrap_or_else(|_| "kavrion-kernel".to_string());
    let provides = loaded
        .as_ref()
        .map(|loaded| loaded.policy.kernel.provider_provides.clone())
        .unwrap_or_else(|_| vec!["linux".to_string()]);

    let local_db_dir = config.options.db_path.join("local");
    let installed_version = local_db::read_version(&local_db_dir, &provider_name);
    let available = available_provider(config, &provider_name);

    let module_check = kavrion_modules::check(root);
    let (module_count, module_issues, module_error) = match &module_check {
        Ok(check) => (check.modules.len(), check.issues.len(), None),
        Err(error) => (0, 0, Some(error.to_string())),
    };
    let modules_root = kavrion_modules::modules_root(root);
    let index_path = kavrion_modules::index_path(root);
    let index_present = index_path.is_file();

    let protected = loaded
        .as_ref()
        .ok()
        .and_then(|loaded| {
            profile
                .as_deref()
                .map(|profile| loaded.policy.protected_packages(profile))
        })
        .unwrap_or_default();

    let policy_value = match &loaded {
        Ok(loaded) => json!({
            "path": policy_path,
            "source": policy_source,
            "applied": enabled,
            "valid": true,
            "error": null,
            "schema": loaded.policy.schema,
            "name": loaded.policy.name,
            "version": loaded.policy.version,
            "profiles": loaded.policy.profiles.keys().collect::<Vec<_>>(),
            "rules": loaded.policy.rules.len(),
            "override_dir": loaded.override_dir,
        }),
        Err(error) => json!({
            "path": policy_path,
            "source": policy_source,
            "applied": enabled,
            "valid": false,
            "error": format!("{error:#}"),
            "schema": null,
            "name": null,
            "version": null,
            "profiles": [],
            "rules": 0,
            "override_dir": KernelPolicy::override_dir(root),
        }),
    };

    if json {
        print_json(&json!({
            "root": root,
            "enabled": enabled,
            "activation": detection.activation.as_str(),
            "profile": profile,
            "profile_path": KernelPolicy::profile_path(root),
            "profile_error": profile_error,
            "policy": policy_value,
            "provider": {
                "name": provider_name,
                "provides": provides,
                "installed": installed_version.is_some(),
                "installed_version": installed_version,
                "available": available.is_some(),
                "available_version": available.as_ref().map(|(_, version)| version),
                "available_repo": available.as_ref().map(|(repo, _)| repo),
            },
            "modules": {
                "root": modules_root,
                "count": module_count,
                "issues": module_issues,
                "error": module_error,
                "index": index_path,
                "index_present": index_present,
            },
            "protected_packages": protected,
        }))?;
        return Ok(());
    }

    println!("Root: {}", root.display());
    println!(
        "Kavrion mode: {} ({})",
        if enabled { "enabled" } else { "disabled" },
        detection.activation.as_str()
    );
    match (&profile, &profile_error) {
        (Some(profile), _) => println!("Active profile: {profile}"),
        (None, Some(error)) => println!("Active profile: invalid ({error})"),
        (None, None) => println!("Active profile: unknown"),
    }
    if enabled {
        println!("Policy: {} ({policy_source})", policy_path.display());
    } else {
        println!(
            "Policy: {} (built-in reference; not applied)",
            policy_path.display()
        );
    }
    match &loaded {
        Ok(loaded) => println!(
            "  schema {}, {} profile(s), {} rule(s)",
            loaded.policy.schema,
            loaded.policy.profiles.len(),
            loaded.policy.rules.len()
        ),
        Err(error) => println!("  invalid: {error}"),
    }
    println!(
        "Provider: {} (installed: {}, available: {})",
        provider_name,
        installed_version.as_deref().unwrap_or("no"),
        available
            .as_ref()
            .map(|(repo, version)| format!("{version} in {repo}"))
            .unwrap_or_else(|| "no".to_string())
    );
    println!(
        "Modules: {module_count} installed under {} (index: {})",
        modules_root.display(),
        if index_present { "present" } else { "missing" }
    );
    if module_issues > 0 {
        println!("  module issues: {module_issues} (run `xpm kavrion modules check`)");
    }
    if let Some(error) = module_error {
        println!("  module scan error: {error}");
    }
    if protected.is_empty() {
        println!("Protected packages: none");
    } else {
        println!("Protected packages: {}", protected.join(", "));
    }
    Ok(())
}

fn raw_profile(root: &Path) -> Option<String> {
    if let Ok(value) = std::env::var("XPM_KAVRION_PROFILE") {
        return Some(value.trim().to_string());
    }
    fs::read_to_string(KernelPolicy::profile_path(root))
        .ok()
        .and_then(|text| {
            text.lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .map(str::to_string)
        })
        .or_else(|| Some("kavrion".to_string()))
}

/// Best provider candidate across the configured sync databases.
fn available_provider(config: &XpmConfig, name: &str) -> Option<(String, String)> {
    let sync_dir = config.options.db_path.join("sync");
    let mut best: Option<(Version, String, String)> = None;
    for repo in &config.repositories {
        let path = sync_dir.join(format!("{}.db", repo.name));
        if !path.is_file() {
            continue;
        }
        let Ok(database) = parse_sync_db_cached(&path, &repo.name) else {
            continue;
        };
        let entry = database
            .entries
            .into_iter()
            .find(|entry| entry.name == name);
        let Some(entry) = entry else {
            continue;
        };
        let version = Version::parse(&entry.version);
        if best
            .as_ref()
            .is_none_or(|(current, _, _)| version > *current)
        {
            best = Some((version, entry.version, repo.name.clone()));
        }
    }
    best.map(|(_, version, repo)| (repo, version))
}
