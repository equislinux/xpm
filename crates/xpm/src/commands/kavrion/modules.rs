//! `xpm kavrion modules` — list, validate and index installed KMA modules.

use std::collections::HashMap;

use anyhow::Result;
use serde_json::json;

use super::{print_json, relative};
use xpm_core::kavrion_modules::{self, ModuleRecord};
use xpm_core::XpmConfig;

pub(super) fn list(config: &XpmConfig, json: bool) -> Result<()> {
    let root = &config.options.root_dir;
    let base = kavrion_modules::modules_root(root);
    let check = kavrion_modules::check(root)?;
    let issues = issues_by_module(&check);

    if json {
        let modules = check
            .modules
            .iter()
            .map(|record| module_json(&base, record, &issues))
            .collect::<Vec<_>>();
        print_json(&json!({ "modules": modules }))?;
        return Ok(());
    }

    if check.modules.is_empty() {
        println!(":: No Kavrion modules installed under {}", base.display());
        return Ok(());
    }

    println!(
        "{:<24} {:<12} {:<28} {:<6} STATUS",
        "NAME", "VERSION", "KERNEL", "ABI"
    );
    for record in &check.modules {
        let metadata = record.metadata.as_ref();
        let name = metadata
            .map(|metadata| metadata.name.as_str())
            .unwrap_or(record.name.as_str());
        let version = metadata
            .map(|metadata| metadata.version.as_str())
            .unwrap_or("-");
        let abi = metadata
            .map(|metadata| format!("{}.{}", metadata.abi_major, metadata.abi_minor))
            .unwrap_or_else(|| "-".to_string());
        let record_issues = issues
            .get(&(record.kernel.clone(), record.name.clone()))
            .map(Vec::len)
            .unwrap_or(0);
        let status = if record_issues == 0 { "ok" } else { "invalid" };
        println!(
            "{:<24} {:<12} {:<28} {:<6} {}",
            name, version, record.kernel, abi, status
        );
    }
    Ok(())
}

pub(super) fn index(config: &XpmConfig, json: bool) -> Result<()> {
    let outcome = kavrion_modules::write_index(&config.options.root_dir)?;
    if json {
        print_json(&json!({
            "path": outcome.path,
            "entries": outcome.entries,
            "changed": outcome.changed,
        }))?;
    } else if outcome.changed {
        println!(
            ":: Kavrion module index updated: {} module(s) at {}",
            outcome.entries,
            outcome.path.display()
        );
    } else {
        println!(
            ":: Kavrion module index is up to date: {} module(s) at {}",
            outcome.entries,
            outcome.path.display()
        );
    }
    Ok(())
}

pub(super) fn check(config: &XpmConfig, json: bool) -> Result<()> {
    let root = &config.options.root_dir;
    let base = kavrion_modules::modules_root(root);
    let check = kavrion_modules::check(root)?;

    if json {
        let issues = check
            .issues
            .iter()
            .map(|issue| {
                json!({
                    "module": issue.module,
                    "kernel": issue.kernel,
                    "path": relative(&base, &issue.path),
                    "message": issue.message,
                })
            })
            .collect::<Vec<_>>();
        print_json(&json!({
            "ok": check.is_ok(),
            "checked": check.modules.len(),
            "issues": issues,
        }))?;
    } else {
        for issue in &check.issues {
            println!(
                ":: module {} ({}): {} [{}]",
                issue.module,
                issue.kernel,
                issue.message,
                relative(&base, &issue.path)
            );
        }
        if check.issues.is_empty() {
            println!(
                ":: {} Kavrion module(s) OK under {}",
                check.modules.len(),
                base.display()
            );
        } else {
            println!(
                ":: {} Kavrion module(s) checked, {} issue(s)",
                check.modules.len(),
                check.issues.len()
            );
        }
    }

    if !check.is_ok() {
        anyhow::bail!(
            "Kavrion module check failed with {} issue(s)",
            check.issues.len()
        );
    }
    Ok(())
}

type IssueMap = HashMap<(String, String), Vec<String>>;

fn issues_by_module(check: &kavrion_modules::ModuleCheck) -> IssueMap {
    let mut map: IssueMap = HashMap::new();
    for issue in &check.issues {
        map.entry((issue.kernel.clone(), issue.module.clone()))
            .or_default()
            .push(issue.message.clone());
    }
    map
}

fn module_json(
    base: &std::path::Path,
    record: &ModuleRecord,
    issues: &IssueMap,
) -> serde_json::Value {
    let metadata = record.metadata.as_ref();
    let record_issues = issues
        .get(&(record.kernel.clone(), record.name.clone()))
        .cloned()
        .unwrap_or_default();
    json!({
        "name": metadata.map(|metadata| metadata.name.as_str()).unwrap_or(record.name.as_str()),
        "version": metadata.map(|metadata| metadata.version.as_str()),
        "release": metadata.map(|metadata| metadata.release),
        "description": metadata.map(|metadata| metadata.description.as_str()),
        "license": metadata.map(|metadata| metadata.license.as_str()),
        "kernel": record.kernel,
        "abi": metadata.map(|metadata| format!("{}.{}", metadata.abi_major, metadata.abi_minor)),
        "path": relative(base, &record.kmod_path),
        "metadata": relative(base, &record.metadata_path),
        "valid": record_issues.is_empty(),
        "issues": record_issues,
    })
}
