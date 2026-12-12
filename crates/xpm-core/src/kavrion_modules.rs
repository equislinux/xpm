//! Kavrion module metadata and index handling.
//!
//! A Kavrion module package installs two files per module:
//!
//! ```text
//! /usr/lib/kavrion/modules/<kernel-version>/<name>.kmod
//! /usr/lib/kavrion/modules/<kernel-version>/<name>.toml
//! ```
//!
//! The TOML file is schema 1 metadata; the `.kmod` file is the loadable
//! module. This module is the single parser/validator used by
//! `xpm kavrion modules ...` and by the post-commit `module-index` policy
//! action. It never invokes `depmod`, `modprobe` or any other external
//! command.
//!
//! The generated `modules.dep` is a consolidated, root-independent index of
//! every installed module. Each line is:
//!
//! ```text
//! <name>\t<version>\t<kernel>\t<kernel>/<name>.kmod
//! ```
//!
//! Lines are sorted by kernel and then module name. The path is relative to
//! `/usr/lib/kavrion/modules` so the same index remains valid inside a
//! chroot or a mounted root.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Deserializer, Serialize};

use crate::error::{XpmError, XpmResult};

/// Module metadata schema accepted by this xpm version.
pub const MODULE_SCHEMA_VERSION: u32 = 1;
/// Root of the installed module tree, relative to the target root.
pub const MODULES_DIR: &str = "usr/lib/kavrion/modules";
/// Root of the installed kernel tree, relative to the target root.
pub const KERNEL_DIR: &str = "usr/lib/kavrion/kernel";
/// Consolidated index file name.
pub const INDEX_FILE: &str = "modules.dep";
/// Metadata suffix.
pub const METADATA_SUFFIX: &str = ".toml";
/// Module suffix.
pub const KMOD_SUFFIX: &str = ".kmod";

const REQUIRED_FIELDS: &[&str] = &[
    "name",
    "version",
    "release",
    "description",
    "license",
    "kernel",
    "abi_major",
    "abi_minor",
];

/// Schema 1 module metadata.
///
/// `schema` may be omitted and defaults to 1. All other fields in
/// [`REQUIRED_FIELDS`] must be present; `depends` and `params` are optional.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct ModuleMetadata {
    #[serde(default = "default_schema")]
    pub schema: u32,
    pub name: String,
    pub version: String,
    #[serde(deserialize_with = "deserialize_release")]
    pub release: u32,
    pub description: String,
    pub license: String,
    pub kernel: String,
    pub abi_major: u16,
    pub abi_minor: u16,
    #[serde(default)]
    pub depends: Vec<String>,
    #[serde(default)]
    pub params: Vec<String>,
}

fn default_schema() -> u32 {
    MODULE_SCHEMA_VERSION
}

/// Accepts `release = 1` and `release = "1"`; packaging tools emit both.
fn deserialize_release<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: Deserializer<'de>,
{
    let value = toml::Value::deserialize(deserializer)?;
    match value {
        toml::Value::Integer(value) => u32::try_from(value).map_err(|_| {
            serde::de::Error::custom("release must fit in an unsigned 32-bit integer")
        }),
        toml::Value::String(value) => value.parse::<u32>().map_err(|_| {
            serde::de::Error::custom("release must be an unsigned integer or numeric string")
        }),
        _ => Err(serde::de::Error::custom(
            "release must be an unsigned integer or numeric string",
        )),
    }
}

impl ModuleMetadata {
    /// Parses metadata and rejects missing required fields, unsupported
    /// schemas and invalid TOML.
    pub fn parse(input: &str) -> XpmResult<Self> {
        let value: toml::Value = toml::from_str(input)
            .map_err(|error| XpmError::Module(format!("invalid metadata TOML: {error}")))?;
        let table = value
            .as_table()
            .ok_or_else(|| XpmError::Module("metadata must be a TOML table".to_string()))?;
        for field in REQUIRED_FIELDS {
            if !table.contains_key(*field) {
                return Err(XpmError::Module(format!(
                    "missing required field '{field}'"
                )));
            }
        }
        let metadata: Self = value
            .try_into()
            .map_err(|error| XpmError::Module(format!("invalid metadata: {error}")))?;
        if metadata.schema != MODULE_SCHEMA_VERSION {
            return Err(XpmError::Module(format!(
                "unsupported metadata schema {} (xpm supports {MODULE_SCHEMA_VERSION})",
                metadata.schema
            )));
        }
        Ok(metadata)
    }

    /// Reads and parses a metadata file.
    pub fn load(path: &Path) -> XpmResult<Self> {
        let text = fs::read_to_string(path).map_err(|error| {
            XpmError::Module(format!("cannot read {}: {error}", path.display()))
        })?;
        Self::parse(&text)
    }

    /// Serializes the metadata as pretty TOML.
    pub fn to_toml(&self) -> XpmResult<String> {
        toml::to_string_pretty(self)
            .map_err(|error| XpmError::Module(format!("cannot serialize metadata: {error}")))
    }

    /// Writes the metadata atomically, creating the parent directory.
    pub fn write(&self, path: &Path) -> XpmResult<()> {
        write_atomic(path, self.to_toml()?.as_bytes())
    }
}

/// One module entry found on disk, including parse failures.
#[derive(Debug, Clone)]
pub struct ModuleRecord {
    /// Kernel directory name (for example `7.3.8.arch1-1-kavrion`).
    pub kernel: String,
    /// Module name (the file stem).
    pub name: String,
    /// Path to `<name>.kmod`.
    pub kmod_path: PathBuf,
    /// Path to `<name>.toml`.
    pub metadata_path: PathBuf,
    /// Parsed metadata, absent when parsing failed.
    pub metadata: Option<ModuleMetadata>,
    /// Parse error for this entry, if any.
    pub parse_error: Option<String>,
}

impl ModuleRecord {
    /// Parsed metadata or an error message.
    pub fn metadata_or_error(&self) -> Result<&ModuleMetadata, String> {
        match (&self.metadata, &self.parse_error) {
            (Some(metadata), _) => Ok(metadata),
            (None, Some(error)) => Err(error.clone()),
            (None, None) => Err("metadata was not parsed".to_string()),
        }
    }

    /// Path to report for validation issues: metadata when present, otherwise
    /// the module file.
    fn report_path(&self) -> &Path {
        if self.metadata_path.exists() {
            &self.metadata_path
        } else {
            &self.kmod_path
        }
    }
}

/// One validation problem for a module.
#[derive(Debug, Clone)]
pub struct ModuleIssue {
    pub module: String,
    pub kernel: String,
    pub path: PathBuf,
    pub message: String,
}

/// Result of scanning and validating all installed modules.
#[derive(Debug, Clone, Default)]
pub struct ModuleCheck {
    pub modules: Vec<ModuleRecord>,
    pub issues: Vec<ModuleIssue>,
}

impl ModuleCheck {
    pub fn is_ok(&self) -> bool {
        self.issues.is_empty()
    }
}

/// Outcome of an index write.
#[derive(Debug, Clone)]
pub struct ModuleIndex {
    pub path: PathBuf,
    pub entries: usize,
    /// `false` when the on-disk index already had identical content.
    pub changed: bool,
}

/// Module tree inside `root`.
pub fn modules_root(root: &Path) -> PathBuf {
    root.join(MODULES_DIR)
}

/// Kernel tree inside `root`.
pub fn kernel_root(root: &Path) -> PathBuf {
    root.join(KERNEL_DIR)
}

/// Consolidated index path inside `root`.
pub fn index_path(root: &Path) -> PathBuf {
    modules_root(root).join(INDEX_FILE)
}

/// Scans every `<kernel>/<name>.toml` and `<kernel>/<name>.kmod` entry.
///
/// `.kmod` files without metadata and metadata without a `.kmod` file are
/// returned as records so callers can report them; parse errors are captured
/// per record instead of aborting the whole scan.
pub fn scan(root: &Path) -> XpmResult<Vec<ModuleRecord>> {
    let modules_root = modules_root(root);
    if !modules_root.exists() {
        return Ok(Vec::new());
    }

    let mut kernel_dirs: Vec<PathBuf> = fs::read_dir(&modules_root)
        .map_err(|error| {
            XpmError::Module(format!("cannot read {}: {error}", modules_root.display()))
        })?
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .map(|entry| entry.path())
        .collect();
    kernel_dirs.sort();

    let mut records = Vec::new();
    for kernel_dir in kernel_dirs {
        let kernel = kernel_dir
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();

        let mut stems: BTreeMap<String, (bool, bool)> = BTreeMap::new();
        for entry in fs::read_dir(&kernel_dir).map_err(|error| {
            XpmError::Module(format!("cannot read {}: {error}", kernel_dir.display()))
        })? {
            let entry = entry.map_err(|error| {
                XpmError::Module(format!("cannot read {}: {error}", kernel_dir.display()))
            })?;
            if !entry
                .file_type()
                .map(|kind| kind.is_file())
                .unwrap_or(false)
            {
                continue;
            }
            let path = entry.path();
            let Some(stem) = path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
            else {
                continue;
            };
            match path.extension().and_then(|extension| extension.to_str()) {
                Some("toml") => stems.entry(stem).or_insert((false, false)).0 = true,
                Some("kmod") => stems.entry(stem).or_insert((false, false)).1 = true,
                _ => {}
            }
        }

        for (name, (has_metadata, has_kmod)) in stems {
            let metadata_path = kernel_dir.join(format!("{name}{METADATA_SUFFIX}"));
            let kmod_path = kernel_dir.join(format!("{name}{KMOD_SUFFIX}"));
            let (metadata, parse_error) = if has_metadata {
                match ModuleMetadata::load(&metadata_path) {
                    Ok(metadata) => (Some(metadata), None),
                    Err(error) => (None, Some(error.to_string())),
                }
            } else {
                (
                    None,
                    Some(format!("missing metadata file {}", metadata_path.display())),
                )
            };
            let parse_error = parse_error.or_else(|| {
                (!has_kmod).then(|| format!("missing module file {}", kmod_path.display()))
            });
            records.push(ModuleRecord {
                kernel: kernel.clone(),
                name,
                kmod_path,
                metadata_path,
                metadata,
                parse_error,
            });
        }
    }

    Ok(records)
}

/// Validates every module against the schema, its directory and the kernel
/// module ABI recorded in `<root>/usr/lib/kavrion/kernel/<kernel>/module-abi`.
pub fn check(root: &Path) -> XpmResult<ModuleCheck> {
    let modules = scan(root)?;
    let mut issues = Vec::new();
    for record in &modules {
        for message in validate_record(root, record) {
            issues.push(ModuleIssue {
                module: record.name.clone(),
                kernel: record.kernel.clone(),
                path: record.report_path().to_path_buf(),
                message,
            });
        }
    }
    Ok(ModuleCheck { modules, issues })
}

/// Validation messages for the metadata itself: schema, required fields and
/// name/kernel consistency. Index generation uses this subset so it does not
/// depend on the kernel tree being present.
pub fn validate_metadata(record: &ModuleRecord) -> Vec<String> {
    let mut issues = Vec::new();
    let metadata = match (&record.metadata, &record.parse_error) {
        (Some(metadata), _) => metadata,
        (None, Some(error)) => {
            issues.push(error.clone());
            return issues;
        }
        (None, None) => {
            issues.push("metadata was not parsed".to_string());
            return issues;
        }
    };

    if metadata.schema != MODULE_SCHEMA_VERSION {
        issues.push(format!(
            "unsupported schema {} (expected {MODULE_SCHEMA_VERSION})",
            metadata.schema
        ));
    }
    if metadata.name.is_empty() {
        issues.push("name is empty".to_string());
    } else if metadata.name != record.name {
        issues.push(format!(
            "name '{}' does not match file stem '{}'",
            metadata.name, record.name
        ));
    }
    if metadata.version.is_empty() {
        issues.push("version is empty".to_string());
    }
    if metadata.description.is_empty() {
        issues.push("description is empty".to_string());
    }
    if metadata.license.is_empty() {
        issues.push("license is empty".to_string());
    }
    if metadata.kernel.is_empty() {
        issues.push("kernel is empty".to_string());
    } else if metadata.kernel != record.kernel {
        issues.push(format!(
            "kernel '{}' does not match directory '{}'",
            metadata.kernel, record.kernel
        ));
    }
    if metadata.abi_major == 0 {
        issues.push("abi_major must be greater than zero".to_string());
    }
    issues
}

/// Validation messages used by index generation: metadata plus the module
/// file. The kernel tree and ABI are validated by
/// [`validate_record`]/[`check`].
pub fn validate_index_record(record: &ModuleRecord) -> Vec<String> {
    let mut issues = validate_metadata(record);
    if record.metadata.is_none() {
        return issues;
    }
    if !record.kmod_path.is_file() {
        issues.push(format!(
            "missing module file {}",
            record.kmod_path.display()
        ));
    } else if fs::metadata(&record.kmod_path)
        .map(|metadata| metadata.len() == 0)
        .unwrap_or(true)
    {
        issues.push(format!(
            "module file {} is empty",
            record.kmod_path.display()
        ));
    }
    issues
}

/// Validation messages for one record, including files, kernel tree and ABI.
/// Empty means the module is valid.
pub fn validate_record(root: &Path, record: &ModuleRecord) -> Vec<String> {
    let mut issues = validate_index_record(record);
    let Some(metadata) = record.metadata.as_ref() else {
        return issues;
    };

    match read_kernel_module_abi(root, &record.kernel) {
        Ok((kernel_major, kernel_minor)) => {
            if metadata.abi_major != kernel_major {
                issues.push(format!(
                    "module ABI {}.{} is incompatible with kernel ABI {}.{}",
                    metadata.abi_major,
                    metadata.abi_minor,
                    kernel_major,
                    kernel_minor
                        .map(|minor| minor.to_string())
                        .unwrap_or_else(|| "?".to_string())
                ));
            } else if let Some(kernel_minor) = kernel_minor {
                if metadata.abi_minor > kernel_minor {
                    issues.push(format!(
                        "module ABI {}.{} requires a newer minor than kernel ABI {}.{}",
                        metadata.abi_major, metadata.abi_minor, kernel_major, kernel_minor
                    ));
                }
            }
        }
        Err(error) => issues.push(error),
    }

    issues
}

fn read_kernel_module_abi(root: &Path, kernel: &str) -> Result<(u16, Option<u16>), String> {
    let directory = kernel_root(root).join(kernel);
    if !directory.is_dir() {
        return Err(format!(
            "kernel '{kernel}' is not installed under {}",
            kernel_root(root).display()
        ));
    }
    let path = directory.join("module-abi");
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    parse_module_abi(&text).ok_or_else(|| {
        format!(
            "{} does not contain a valid 'KMA <major>[.<minor>]' ABI",
            path.display()
        )
    })
}

/// Parses `KMA 1`, `KMA 1.2`, `1` or `1.2`.
pub fn parse_module_abi(text: &str) -> Option<(u16, Option<u16>)> {
    let first = text.lines().next()?.trim();
    let value = first.strip_prefix("KMA").map(str::trim).unwrap_or(first);
    if value.is_empty() {
        return None;
    }
    let (major, minor) = match value.split_once('.') {
        Some((major, minor)) => (major, Some(minor)),
        None => (value, None),
    };
    let major: u16 = major.parse().ok()?;
    let minor = match minor {
        Some(minor) => Some(minor.parse().ok()?),
        None => None,
    };
    Some((major, minor))
}

/// Renders the consolidated index from a validated module list.
pub fn render_index(modules: &[ModuleRecord]) -> String {
    let mut entries: Vec<(&str, &str, &str)> = modules
        .iter()
        .filter_map(|record| {
            record.metadata.as_ref().map(|metadata| {
                (
                    metadata.name.as_str(),
                    metadata.version.as_str(),
                    record.kernel.as_str(),
                )
            })
        })
        .collect();
    entries.sort_by(|left, right| {
        left.2
            .cmp(right.2)
            .then_with(|| left.0.cmp(right.0))
            .then_with(|| left.1.cmp(right.1))
    });

    let mut output = String::new();
    for (name, version, kernel) in entries {
        output.push_str(name);
        output.push('\t');
        output.push_str(version);
        output.push('\t');
        output.push_str(kernel);
        output.push('\t');
        output.push_str(kernel);
        output.push('/');
        output.push_str(name);
        output.push_str(KMOD_SUFFIX);
        output.push('\n');
    }
    output
}

/// Writes the consolidated `modules.dep` atomically.
///
/// The write is idempotent: when the file already has identical content it is
/// left untouched. Invalid modules abort the write so the index never
/// advertises metadata that `modules check` rejects.
pub fn write_index(root: &Path) -> XpmResult<ModuleIndex> {
    let modules = scan(root)?;
    let mut first_issue: Option<(String, String, String)> = None;
    let mut issue_count = 0usize;
    for record in &modules {
        for message in validate_index_record(record) {
            issue_count += 1;
            first_issue
                .get_or_insert_with(|| (record.name.clone(), record.kernel.clone(), message));
        }
    }
    if let Some((module, kernel, message)) = first_issue {
        return Err(XpmError::Module(format!(
            "cannot write module index: {issue_count} issue(s); first: {module} ({kernel}) {message}"
        )));
    }

    let path = index_path(root);
    let content = render_index(&modules);
    let changed = match fs::read_to_string(&path) {
        Ok(existing) => existing != content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
        Err(error) => {
            return Err(XpmError::Module(format!(
                "cannot read {}: {error}",
                path.display()
            )));
        }
    };
    if changed {
        write_atomic(&path, content.as_bytes())?;
    }
    Ok(ModuleIndex {
        path,
        entries: modules.len(),
        changed,
    })
}

/// Writes `contents` to `path` through a temporary file in the same
/// directory followed by an atomic rename.
///
/// Existing permissions are preserved; a missing parent directory is created.
pub fn write_atomic(path: &Path, contents: &[u8]) -> XpmResult<()> {
    let parent = path.parent().ok_or_else(|| {
        XpmError::Module(format!(
            "cannot write {}: no parent directory",
            path.display()
        ))
    })?;
    fs::create_dir_all(parent)?;

    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let temporary = parent.join(format!(".{file_name}.tmp.{}.{nonce}", std::process::id()));

    let permissions = fs::metadata(path)
        .ok()
        .map(|metadata| metadata.permissions());
    let result = (|| -> XpmResult<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(contents)?;
        file.sync_all()?;
        drop(file);
        if let Some(permissions) = permissions {
            fs::set_permissions(&temporary, permissions)?;
        }
        fs::rename(&temporary, path)?;
        // Best effort: persist the directory entry.
        if let Ok(directory) = File::open(parent) {
            let _ = directory.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

#[cfg(test)]
mod tests;
