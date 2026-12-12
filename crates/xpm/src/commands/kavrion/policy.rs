//! `xpm kavrion policy` — show, validate and list the installed policy.

use anyhow::{Context, Result};
use serde_json::json;

use super::{load_policy, print_json};
use xpm_core::kernel_policy::KernelPolicy;
use xpm_core::XpmConfig;

pub(super) fn show(config: &XpmConfig, json: bool) -> Result<()> {
    let root = &config.options.root_dir;
    let loaded = load_policy(root)?;
    if json {
        print_json(&serde_json::to_value(&loaded.policy).context("failed to serialize policy")?)?;
        return Ok(());
    }

    let policy = &loaded.policy;
    println!("Policy: {}", loaded.path.display());
    println!(
        "Source: {}",
        if loaded.builtin {
            "built-in safety floor (kavrion-kernel-policy not installed)"
        } else {
            "kavrion-kernel-policy"
        }
    );
    println!(
        "Name: {} {} (schema {})",
        policy.name, policy.version, policy.schema
    );
    println!("Profiles: {}", profile_names(policy).join(", "));
    println!("Rules: {}", policy.rules.len());
    println!(
        "Kernel provider: {} (provides: {})",
        policy.kernel.provider,
        policy.kernel.provider_provides.join(", ")
    );
    println!("Overrides: {}", loaded.override_dir.display());
    Ok(())
}

pub(super) fn check(config: &XpmConfig, json: bool) -> Result<()> {
    let root = &config.options.root_dir;
    match load_policy(root) {
        Ok(loaded) => {
            let policy = &loaded.policy;
            if json {
                print_json(&json!({
                    "valid": true,
                    "path": loaded.path,
                    "source": if loaded.builtin { "builtin" } else { "file" },
                    "schema": policy.schema,
                    "name": policy.name,
                    "version": policy.version,
                    "profiles": policy.profiles.keys().collect::<Vec<_>>(),
                    "rules": policy.rules.len(),
                }))?;
            } else {
                println!(
                    ":: Kavrion policy OK: {} (schema {}, {} profile(s), {} rule(s))",
                    loaded.path.display(),
                    policy.schema,
                    policy.profiles.len(),
                    policy.rules.len()
                );
            }
            Ok(())
        }
        Err(error) => {
            let path = std::env::var_os("XPM_KERNEL_POLICY")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| KernelPolicy::default_path(root));
            let message = format!("{error:#}");
            if json {
                print_json(&json!({
                    "valid": false,
                    "path": path,
                    "error": message,
                }))?;
            }
            anyhow::bail!("Kavrion policy check failed: {message}")
        }
    }
}

pub(super) fn rules(config: &XpmConfig, json: bool) -> Result<()> {
    let loaded = load_policy(&config.options.root_dir)?;
    let policy = &loaded.policy;
    if json {
        print_json(&json!({
            "path": loaded.path,
            "source": if loaded.builtin { "builtin" } else { "file" },
            "profiles": &policy.profiles,
            "rules": &policy.rules,
        }))?;
        return Ok(());
    }

    println!("Profiles ({}):", policy.profiles.len());
    for (name, profile) in &policy.profiles {
        println!(
            "  {name}: arch_repositories={} kernel_provider={} modules={} dkms={} \
             linux_firmware={} linux_api_headers={} linux_headers={}",
            profile.arch_repositories,
            profile.kernel_provider,
            profile.modules,
            profile.dkms,
            profile.linux_firmware,
            profile.linux_api_headers,
            profile.linux_headers
        );
    }

    println!("Rules ({}):", policy.rules.len());
    for rule in &policy.rules {
        println!("  [{}] {}: {}", rule.action, rule.id, rule.reason);
        print_list("packages", &rule.packages);
        print_list("patterns", &rule.patterns);
        print_list("exceptions", &rule.exceptions);
        print_list("provides", &rule.provides);
        print_list("depends", &rule.depends);
        print_list("profiles", &rule.profiles);
        if let Some(provider) = &rule.provider {
            println!("    provider: {provider}");
        }
    }
    Ok(())
}

fn profile_names(policy: &KernelPolicy) -> Vec<&str> {
    policy
        .profiles
        .keys()
        .map(String::as_str)
        .collect::<Vec<_>>()
}

fn print_list(label: &str, values: &[String]) {
    if !values.is_empty() {
        println!("    {label}: {}", values.join(", "));
    }
}
