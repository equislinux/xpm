//! `xpm kavrion providers` — kernel provider mapping and blocked kernels.

use anyhow::{Context, Result};
use serde_json::json;

use super::{load_policy, print_json};
use xpm_core::XpmConfig;

pub(super) fn run(config: &XpmConfig, json: bool) -> Result<()> {
    let root = &config.options.root_dir;
    let loaded = load_policy(root)?;
    let policy = &loaded.policy;
    let profile = policy
        .active_profile_at(root)
        .context("kernel policy profile")?;
    let blocked = policy.blocked_kernels(&profile);
    let patterns = policy.blocked_kernel_patterns(&profile);

    if json {
        print_json(&json!({
            "profile": profile,
            "provider": policy.kernel.provider,
            "provides": policy.kernel.provider_provides,
            "blocked_kernels": blocked,
            "blocked_patterns": patterns,
            "provider_conflicts": policy.kernel.provider_conflicts,
        }))?;
        return Ok(());
    }

    println!(
        "Kernel provider: {} (profile {profile})",
        policy.kernel.provider
    );
    for provide in &policy.kernel.provider_provides {
        println!("  {provide} -> {}", policy.kernel.provider);
    }
    if blocked.is_empty() {
        println!("Blocked kernels: none");
    } else {
        println!("Blocked kernels: {}", blocked.join(", "));
    }
    if !patterns.is_empty() {
        println!("Blocked patterns: {}", patterns.join(", "));
    }
    Ok(())
}
