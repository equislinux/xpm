//! Pre/post operation hooks for transactions.
//!
//! Hooks provide extensible points to execute arbitrary logic before and
//! after install, remove, and upgrade operations. Built-in hooks include
//! local database registration and file removal.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use tar;
use xz2::read::XzDecoder;
use zstd::Decoder;

use crate::error::{XpmError, XpmResult};
use crate::kernel_policy::KernelPolicy;

/// Extension appended when a modified configuration file must be preserved.
const PACNEW_SUFFIX: &str = ".pacnew";
/// Extension appended when a modified configuration file is left behind by a
/// removal or by an upgrade that drops it (`--nosave` disables this).
const PACSAVE_SUFFIX: &str = ".pacsave";

/// A hook that executes before or after an operation.
pub trait Hook: Send + Sync {
    fn prepare<'a>(&'a self, _context: &'a HookContext) -> XpmResult<Option<PreparedHook<'a>>> {
        Ok(None)
    }

    fn name(&self) -> &str;
    fn run(&self, context: &HookContext) -> XpmResult<()>;
}

/// Context passed to hooks during execution.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScriptletMode {
    /// Run when the target shell exists; skip with a warning otherwise.
    #[default]
    Auto,
    /// Never run package scriptlets.
    Skip,
    /// Fail the transaction if a scriptlet cannot run or exits nonzero.
    Require,
}

#[derive(Clone, Debug)]
pub struct HookContext {
    pub operation_type: OperationType,
    pub pkg_name: String,
    pub pkg_version: String,
    /// Version being replaced (upgrades only). Lets config-file handling find
    /// the previous manifest without guessing.
    pub old_version: Option<String>,
    pub pkg_file: Option<PathBuf>,
    pub root_dir: PathBuf,
    pub local_db_dir: PathBuf,
    /// Keep modified configuration files on remove/upgrade (`--nosave` disables).
    pub save_configs: bool,
    pub shell_integration: bool,
    pub scriptlet_mode: ScriptletMode,
    /// Kavrion kernel policy active for this transaction. Hooks consult it to
    /// skip protected scriptlets; `None` means no policy is attached (for
    /// example, a rollback driven outside the install/upgrade/remove paths).
    pub kernel_policy: Option<Arc<KernelPolicy>>,
    /// Metadata parsed once by the install/upgrade loop. When present the
    /// hooks avoid reopening the package archive just to read .PKGINFO,
    /// .MTREE or .INSTALL.
    pub metadata: Option<Arc<crate::package::PackageMetadata>>,
    /// Install reason persisted with the package record.
    pub reason: crate::install_reason::InstallReason,
    /// Repository the package came from, persisted with the record.
    pub origin: Option<String>,
    /// File paths shipped by every target in the transaction. Upgrade cleanup
    /// must not delete a file that another target is taking over (for example
    /// a library moving from `openssl` to `openssl-3`).
    pub transaction_paths: Option<Arc<HashSet<String>>>,
    /// True when this operation runs inside a parallel extraction batch.
    /// Sibling workers may create directories concurrently, so destructive
    /// empty-directory pruning is disabled.
    pub parallel_extraction: bool,
}

#[derive(Clone, Debug, Copy, PartialEq, Eq)]
pub enum OperationType {
    Install,
    Remove,
    Upgrade,
}

mod extraction;
mod fsutil;
mod local_db;
mod metadata;
mod removal;
mod scriptlet;

pub use extraction::FileExtractionHook;
pub use local_db::LocalDbHook;
pub use metadata::MetadataLoadHook;
pub use removal::FileRemovalHook;
pub use scriptlet::{PostScriptletHook, PreScriptletHook};

use crate::shell::shell_quote;
use extraction::{append_suffix, load_installed_hashes};
use fsutil::*;
use removal::{prune_empty_ancestors, remove_tracked_path};
use scriptlet::{ensure_shell_path_on_bash_zsh, ensure_shell_shim};

/// Hook chain executor — runs multiple hooks in sequence.
pub struct HookChain {
    hooks: Vec<Box<dyn Hook>>,
}

/// Work prepared before package files are changed and applied at the hook's usual position.
pub type PreparedHook<'a> = Box<dyn FnOnce() -> XpmResult<()> + 'a>;

impl HookChain {
    pub fn new() -> Self {
        HookChain { hooks: Vec::new() }
    }

    pub fn add_hook(&mut self, hook: Box<dyn Hook>) {
        self.hooks.push(hook);
    }

    pub fn run(&self, context: &HookContext) -> XpmResult<()> {
        let hook_error = |hook: &dyn Hook, error: XpmError| {
            XpmError::Package(format!("hook '{}' failed: {}", hook.name(), error))
        };
        let prepared = self
            .hooks
            .iter()
            .map(|hook| {
                hook.prepare(context)
                    .map_err(|error| hook_error(hook.as_ref(), error))
            })
            .collect::<XpmResult<Vec<_>>>()?;

        for (hook, prepared) in self.hooks.iter().zip(prepared) {
            let result = match prepared {
                Some(apply) => apply(),
                None => hook.run(context),
            };
            result.map_err(|error| hook_error(hook.as_ref(), error))?;
        }
        Ok(())
    }

    pub fn hooks(&self) -> &[Box<dyn Hook>] {
        &self.hooks
    }
}

impl Default for HookChain {
    fn default() -> Self {
        let mut chain = HookChain::new();
        // Hook order: pre-scriptlet → file extraction → file removal → post-scriptlet → local db
        chain.add_hook(Box::new(MetadataLoadHook));
        chain.add_hook(Box::new(PreScriptletHook));
        chain.add_hook(Box::new(FileExtractionHook));
        chain.add_hook(Box::new(FileRemovalHook));
        chain.add_hook(Box::new(PostScriptletHook));
        chain.add_hook(Box::new(LocalDbHook));
        chain
    }
}

#[cfg(test)]
mod tests;
