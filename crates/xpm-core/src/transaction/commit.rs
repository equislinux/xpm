//! Commit phase: extract, remove and journal the transaction.

use super::*;

impl Transaction {
    /// Execute the transaction: write changes to filesystem.
    ///
    /// Safe installs and (when opt-in) safe upgrades are independent: their
    /// hook chains touch separate package directories and files already
    /// checked for conflicts. They are extracted in parallel in consecutive
    /// batches; removals, scriptlet packages and upgrades with configuration
    /// backups remain sequential to preserve lifecycle ordering.
    pub fn commit(&mut self) -> XpmResult<()> {
        if self.state != TransactionState::Prepared {
            return Err(XpmError::Package(
                "transaction must be prepared before commit".to_string(),
            ));
        }

        let operations = self.operations.clone();
        let total = operations.len();
        let install_total = operations
            .iter()
            .filter(|op| {
                matches!(
                    op,
                    TransactionOp::Install { .. } | TransactionOp::Upgrade { .. }
                )
            })
            .count();
        let remove_total = operations
            .iter()
            .filter(|op| matches!(op, TransactionOp::Remove { .. }))
            .count();
        let (label, progress_total) = if remove_total == 0 {
            ("Installing packages", install_total)
        } else if install_total == 0 {
            ("Removing packages", remove_total)
        } else {
            ("Applying package changes", total)
        };
        let operation_progress = (progress_total > 0)
            .then(|| OperationProgress::new(label, progress_total, BarFill::Slash));

        let mut index = 0;
        while index < total {
            let op = &operations[index];
            if self.parallel_operation_metadata(op).is_some() {
                let mut batch = Vec::new();
                while index < total {
                    let candidate = &operations[index];
                    let Some(metadata) = self.parallel_operation_metadata(candidate) else {
                        break;
                    };
                    batch.push((candidate.clone(), metadata));
                    index += 1;
                }
                self.commit_parallel_batch(&batch)?;
                for (op, _) in &batch {
                    match op {
                        TransactionOp::Install {
                            pkg_name,
                            pkg_version,
                            ..
                        } => {
                            self.write_version(pkg_name, pkg_version)?;
                            self.log(&format!("installed {} {}", pkg_name, pkg_version))?;
                        }
                        TransactionOp::Upgrade {
                            pkg_name,
                            old_version,
                            new_version,
                            ..
                        } => {
                            self.write_version(pkg_name, new_version)?;
                            self.log(&format!(
                                "upgraded {} {} -> {}",
                                pkg_name, old_version, new_version
                            ))?;
                        }
                        TransactionOp::Remove { .. } => {}
                    }
                    if let Some(progress) = &operation_progress {
                        progress.advance();
                    }
                }
                continue;
            }

            print_operation_progress(index + 1, total, op);
            match op.clone() {
                TransactionOp::Install {
                    pkg_name,
                    pkg_version,
                    pkg_file,
                    reason,
                    origin,
                    ..
                } => {
                    self.execute_install(
                        &pkg_name,
                        &pkg_version,
                        &pkg_file,
                        reason,
                        origin.as_deref(),
                    )?;
                }
                TransactionOp::Remove { pkg_name } => {
                    self.execute_remove(&pkg_name)?;
                }
                TransactionOp::Upgrade {
                    pkg_name,
                    old_version,
                    new_version,
                    new_pkg_file,
                    reason,
                    origin,
                    ..
                } => {
                    self.execute_upgrade(
                        &pkg_name,
                        &old_version,
                        &new_version,
                        &new_pkg_file,
                        reason,
                        origin.as_deref(),
                    )?;
                }
            }
            if let Some(progress) = &operation_progress {
                progress.advance();
            }
            index += 1;
        }
        if let Some(progress) = &operation_progress {
            progress.finish();
        }

        self.state = TransactionState::Committed;
        self.log("committed")?;

        Ok(())
    }

    /// Metadata for an operation that can safely be extracted in parallel.
    ///
    /// Installs keep their existing behavior. Upgrades join only when the
    /// opt-in flag is enabled and the package has neither a scriptlet nor any
    /// configuration backup (new or old), so `.pacnew`/`.pacsave` handling and
    /// lifecycle ordering cannot interleave.
    pub(super) fn parallel_operation_metadata(
        &self,
        op: &TransactionOp,
    ) -> Option<Arc<PackageMetadata>> {
        if self.shell_integration || self.hooks_chain.is_none() {
            return None;
        }
        match op {
            TransactionOp::Install { pkg_file, .. } => {
                let metadata = self.metadata_cache.get(pkg_file)?;
                // A .INSTALL scriptlet keeps the package on the sequential
                // path so pre/post hooks and package order remain observable.
                // In skip mode the scriptlets are never executed, so
                // extraction can be batched with the other pure installs.
                if metadata.install_script.is_some() && self.scriptlet_mode != ScriptletMode::Skip {
                    return None;
                }
                Some(metadata.clone())
            }
            TransactionOp::Upgrade {
                pkg_name,
                new_pkg_file,
                ..
            } => {
                if !self.parallel_upgrade_extract {
                    return None;
                }
                let metadata = self.metadata_cache.get(new_pkg_file)?;
                if metadata.install_script.is_some() && self.scriptlet_mode != ScriptletMode::Skip {
                    return None;
                }
                if !metadata.meta.backup.is_empty() {
                    return None;
                }
                let old_backups =
                    crate::local_db::read_backup_list(&self.local_db_dir, pkg_name).ok()?;
                if !old_backups.is_empty() {
                    return None;
                }
                Some(metadata.clone())
            }
            TransactionOp::Remove { .. } => None,
        }
    }

    /// Extract a batch of pure installs using all available cores (capped).
    pub(super) fn commit_parallel_batch(
        &self,
        batch: &[(TransactionOp, Arc<PackageMetadata>)],
    ) -> XpmResult<()> {
        let Some(hooks) = self.hooks_chain.as_ref() else {
            return Err(XpmError::Transaction(
                "parallel install batch requires a hook chain".to_string(),
            ));
        };
        let workers = extraction_workers(batch.len());
        if workers <= 1 {
            for (op, metadata) in batch {
                run_parallel_operation(self, hooks, op, metadata)?;
            }
            return Ok(());
        }

        let next = AtomicUsize::new(0);
        let errors: Mutex<Option<String>> = Mutex::new(None);
        let root_dir = self.root_dir.clone();
        let local_db_dir = self.local_db_dir.clone();
        let save_configs = self.save_configs;
        let scriptlet_mode = self.scriptlet_mode;
        let kernel_policy = self.kernel_policy.clone();
        let transaction_paths = self.transaction_paths.clone();
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some((op, metadata)) = batch.get(index) else {
                        break;
                    };
                    let result = run_parallel_operation_parts(
                        hooks,
                        &root_dir,
                        &local_db_dir,
                        save_configs,
                        scriptlet_mode,
                        kernel_policy.clone(),
                        transaction_paths.clone(),
                        op,
                        metadata,
                    );
                    if let Err(err) = result {
                        if let Ok(mut slot) = errors.lock() {
                            if slot.is_none() {
                                *slot = Some(format!("{err}"));
                            }
                        }
                        break;
                    }
                });
            }
        });

        let errors = errors
            .into_inner()
            .unwrap_or_else(|poison| poison.into_inner());
        if let Some(err) = errors {
            return Err(XpmError::Transaction(format!(
                "parallel extraction failed: {err}"
            )));
        }
        Ok(())
    }

    pub(super) fn write_version(&self, pkg_name: &str, pkg_version: &str) -> XpmResult<()> {
        let db_entry = self.local_db_dir.join(pkg_name);
        fs::create_dir_all(&db_entry)?;
        fs::write(db_entry.join("version"), pkg_version)?;
        Ok(())
    }
}
