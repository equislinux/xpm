//! Conflict checks against targets and the live filesystem.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::thread;

use super::*;

struct PreparedTarget<'a> {
    manifest: &'a TargetManifest,
    files: Vec<String>,
    file_set: HashSet<String>,
    old_files: HashSet<String>,
    backups: HashSet<String>,
}

/// Finds all file conflicts for the given targets.
///
/// This is the compatibility wrapper for callers that do not replace any
/// installed package (plain installs). Upgrades and replacements must use
/// [`check_file_conflicts_with_removals`] so files moving from an old package
/// to another package in the same transaction are not reported as conflicts.
pub fn check_file_conflicts(
    root: &Path,
    installed: &[InstalledManifest],
    targets: &[TargetManifest],
    overwrite: &OverwritePatterns,
) -> XpmResult<Vec<FileConflict>> {
    check_file_conflicts_with_removals(root, installed, targets, &HashSet::new(), overwrite)
}

/// Finds all file conflicts, treating the files of packages named in
/// `removed` as transferable to other targets in the same transaction.
///
/// `removed` contains every installed package whose old version is going away
/// (upgrades, replacements and removals). A path owned by one of those packages
/// is free for another target to claim, unless a package outside the
/// transaction still owns it. This mirrors libalpm's `removed_files` handling.
pub fn check_file_conflicts_with_removals(
    root: &Path,
    installed: &[InstalledManifest],
    targets: &[TargetManifest],
    removed: &HashSet<String>,
    overwrite: &OverwritePatterns,
) -> XpmResult<Vec<FileConflict>> {
    let installed = prepare_installed(installed)?;
    let owners = OwnerIndex::new(&installed);
    let targets = prepare_targets(targets)?;

    let mut conflicts = Vec::new();

    // Index targets by their canonical path once. Only packages that ship the
    // same path need a pairwise comparison, so large upgrade transactions no
    // longer perform an O(n²) sweep over every package pair.
    find_all_target_conflicts(root, &targets, overwrite, &mut conflicts);
    find_all_filesystem_conflicts(root, &owners, &targets, removed, overwrite, &mut conflicts);

    conflicts.sort_by(|left, right| {
        left.path
            .cmp(&right.path)
            .then_with(|| left.target.cmp(&right.target))
            .then_with(|| left.other_target.cmp(&right.other_target))
            .then_with(|| left.kind.cmp(&right.kind))
            .then_with(|| left.owner.cmp(&right.owner))
    });

    Ok(conflicts)
}

fn prepare_installed(installed: &[InstalledManifest]) -> XpmResult<Vec<PreparedInstalled>> {
    installed
        .iter()
        .map(|manifest| {
            let files = normalize_list(&manifest.name, &manifest.files)?;
            Ok(PreparedInstalled {
                name: manifest.name.clone(),
                files: files.into_iter().collect(),
            })
        })
        .collect()
}

fn prepare_targets(targets: &[TargetManifest]) -> XpmResult<Vec<PreparedTarget<'_>>> {
    targets
        .iter()
        .map(|manifest| {
            let mut files = normalize_list(&manifest.name, &manifest.files)?;
            let old_files_list = normalize_list(&manifest.name, &manifest.old_files)?;
            let backups_list = normalize_list(&manifest.name, &manifest.backups)?;

            files.sort();
            let file_set = files.iter().cloned().collect();

            Ok(PreparedTarget {
                manifest,
                files,
                file_set,
                old_files: old_files_list.into_iter().collect(),
                backups: backups_list.into_iter().collect(),
            })
        })
        .collect()
}

fn find_all_target_conflicts(
    root: &Path,
    targets: &[PreparedTarget<'_>],
    overwrite: &OverwritePatterns,
    conflicts: &mut Vec<FileConflict>,
) {
    let mut by_key: HashMap<&str, Vec<usize>> = HashMap::new();

    for (index, target) in targets.iter().enumerate() {
        for path in &target.files {
            let key = path.strip_suffix('/').unwrap_or(path);
            let bucket = by_key.entry(key).or_default();
            if !bucket.contains(&index) {
                bucket.push(index);
            }
        }
    }

    for (key, indices) in by_key {
        if indices.len() < 2 {
            continue;
        }
        for left in 0..indices.len() {
            for right in left + 1..indices.len() {
                let first = &targets[indices[left]];
                let second = &targets[indices[right]];
                let (first_file, first_dir) = path_forms(first, key);
                let (second_file, _) = path_forms(second, key);

                // Two packages may share a directory; that is not a conflict.
                // If either side ships the path as a file, the pair conflicts
                // exactly once, matching the previous sorted-merge behavior.
                if first_file.is_none() && second_file.is_none() {
                    continue;
                }

                let first_path = first_file
                    .or(first_dir)
                    .expect("indexed target path must exist");
                let rooted_path = rooted(root, first_path);
                let forced = overwrite.matches(first_path, &rooted_path)
                    && second.file_set.contains(first_path);
                if forced {
                    continue;
                }

                conflicts.push(FileConflict {
                    target: first.manifest.name.clone(),
                    path: rooted_path,
                    kind: ConflictKind::TargetTarget,
                    owner: None,
                    other_target: Some(second.manifest.name.clone()),
                });
            }
        }
    }
}

/// File and directory spellings of `key` in a target (`foo` and `foo/`).
fn path_forms<'a>(target: &'a PreparedTarget<'_>, key: &str) -> (Option<&'a str>, Option<&'a str>) {
    let mut file = None;
    let mut dir = None;
    for path in &target.files {
        if path.strip_suffix('/').unwrap_or(path) != key {
            continue;
        }
        if path.ends_with('/') {
            dir = Some(path.as_str());
        } else {
            file = Some(path.as_str());
        }
    }
    (file, dir)
}

fn find_all_filesystem_conflicts(
    root: &Path,
    owners: &OwnerIndex,
    targets: &[PreparedTarget<'_>],
    removed: &HashSet<String>,
    overwrite: &OverwritePatterns,
    conflicts: &mut Vec<FileConflict>,
) {
    if targets.is_empty() {
        return;
    }

    let workers = std::thread::available_parallelism()
        .map(|value| value.get())
        .unwrap_or(4)
        .min(8)
        .min(targets.len());
    let results: Mutex<Vec<Option<Vec<FileConflict>>>> =
        Mutex::new((0..targets.len()).map(|_| None).collect());
    let next = AtomicUsize::new(0);

    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(target) = targets.get(index) else {
                    break;
                };
                let mut found = Vec::new();
                find_filesystem_conflicts(root, owners, target, removed, overwrite, &mut found);
                if let Ok(mut slots) = results.lock() {
                    slots[index] = Some(found);
                }
            });
        }
    });

    let results = results
        .into_inner()
        .unwrap_or_else(|poison| poison.into_inner());
    for found in results.into_iter().flatten() {
        conflicts.extend(found);
    }
}

fn find_filesystem_conflicts(
    root: &Path,
    owners: &OwnerIndex,
    target: &PreparedTarget<'_>,
    removed: &HashSet<String>,
    overwrite: &OverwritePatterns,
    conflicts: &mut Vec<FileConflict>,
) {
    for relative in &target.files {
        if target.old_files.contains(relative) {
            continue;
        }

        let stat_relative = relative.trim_end_matches('/');
        let rooted_path = root.join(stat_relative);
        let metadata = match fs::symlink_metadata(&rooted_path) {
            Ok(metadata) => metadata,
            Err(_) => continue,
        };

        let incoming_directory = relative.ends_with('/');
        let filesystem_directory = metadata.file_type().is_dir();

        if incoming_directory && filesystem_directory {
            continue;
        }

        let lookup = if incoming_directory {
            &relative[..relative.len() - 1]
        } else {
            relative.as_str()
        };
        let rooted_lookup = root.join(lookup);
        let rooted_lookup_str = rooted_lookup.to_string_lossy();
        let owners = owners.find(lookup, removed);

        if incoming_directory && !filesystem_directory {
            if target.old_files.contains(lookup) {
                continue;
            }
            if target.backups.contains(lookup) && !owners.any {
                continue;
            }
            if overwrite.matches(lookup, &rooted_lookup_str) {
                continue;
            }
        } else if !incoming_directory && filesystem_directory {
            let directory = format!("{lookup}/");
            if target.old_files.contains(&directory)
                && dir_belongsto_pkgs(root, &directory, &target.old_files)
            {
                continue;
            }
            if target.backups.contains(lookup) && !owners.any {
                continue;
            }
        } else {
            if target.backups.contains(lookup) && !owners.any {
                continue;
            }
            if overwrite.matches(lookup, &rooted_lookup_str) {
                continue;
            }
        }

        // The file is leaving with a package that is upgraded, replaced or
        // removed in this same transaction: another target may take it over.
        // If a package outside the transaction still owns it, it stays a
        // conflict (reported below with that package's name).
        if owners.all_removed {
            continue;
        }

        let kind = if owners.remaining.is_some() {
            ConflictKind::FilesystemOwned
        } else {
            ConflictKind::FilesystemUnowned
        };

        conflicts.push(FileConflict {
            target: target.manifest.name.clone(),
            path: rooted_lookup_str.into_owned(),
            kind,
            owner: owners.remaining,
            other_target: None,
        });
    }
}
