# Changelog

All notable changes to this project are documented in this file.

## [Unreleased]

### Added

- Kavrion kernel policy engine in `xpm-core` (`kernel_policy`): schema 1 TOML,
  built-in Arch-kernel safety floor, `kavrion`/`arch-compat` profiles, local
  overlays, request and plan checks, hook/action validation and
  `candidate_allowed` filtering.
- `xpm install --force` overrides policy `block` rules for one transaction and
  warns; it never overrides `deny` rules or signature verification.
- `install` filters policy-blocked candidates before dependency resolution and
  checks the resolved plan, so `kavrion-kernel` satisfies `linux` without the
  Arch kernel winning through `provides`.
- Transaction enforcement: `[hooks].skip_scriptlets` skips matching `.INSTALL`
  scriptlets in auto mode, `[hooks].deny_targets`/`deny_commands` skip ALPM
  hooks, and `[[actions]]` run after commit (`kernel-sync`,
  `policy-reload`/`module-index`; `boot-sync` warns until implemented).
  Executed and skipped actions are recorded in the journal.
- `remove` enforces `protect` and `deny` rules (`--force` overrides `protect`
  only), and `upgrade` filters blocked candidates, checks the plan and blocks
  blocked kernels unless `--force`.
- Transactions run with `--force` record a compatible `forced` journal array
  with the package, operation and `policy --force` reason.
- New `xpm kavrion` namespace: `status`, `profile`, `policy`
  (`show`/`check`/`rules`), `modules` (`list`/`index`/`check`) and
  `providers`, with `--json` output and `--root` support. `profile` writes
  `/etc/kavrion/profile` atomically and validates the name against the policy.
- `xpm-core::kavrion_modules` parses schema 1 module metadata, validates the
  file stem, kernel directory and `module-abi`, and generates the consolidated
  `modules.dep` index atomically and idempotently. The `module-index` policy
  action now uses it and records the result in the journal.
- Versioned `linux` requests and direct versioned dependencies of explicit
  packages now fail with a policy diagnostic before dependency resolution,
  naming the provider (or the declaring package) and pointing to
  `--assume-installed linux=<version>` or `--force`. Transitive versioned
  dependencies keep the generic resolver conflict.
- Docs: `docs/en/kavrion-integration.md`, `docs/es/kavrion-integration.md`,
  CLI/README links and updated `kernel-policy.md` in both languages.

### Changed

- Kavrion integration is now strictly opt-in so generic xpm keeps upstream
  behavior. `KernelPolicy::load_system()` is gone; `ActiveKernelPolicy::load`
  detects `XPM_KAVRION=1|0`, then `XPM_KERNEL_POLICY`/`XPM_KAVRION_PROFILE`,
  then `<root>/etc/kavrion/profile`, then
  `<root>/usr/share/kavrion/kernel-policy/policy.toml`, always under
  `config.options.root_dir`. With Kavrion disabled, `install`, `upgrade` and
  `remove` do not load the policy, filter candidates, block `linux`, skip
  scriptlets/ALPM hooks, run policy actions or journal `policy --force`.
  `xpm kavrion` remains available for diagnostics and `status` reports
  `enabled`/`activation`, showing the embedded floor as a reference only when
  disabled. Opt-in activation is an upstream requirement; Kavrion systems
  enable it with the policy package or `/etc/kavrion/profile`.
- Tests: unit coverage for detection precedence and generic scriptlets, plus
  integration coverage for generic install/upgrade/remove, forced mode and
  disabled `kavrion status`. Docs updated in both languages (kernel policy,
  Kavrion integration, CLI env vars and README).

## [0.1.1] - 2026-11-28

### Performance

- `upgrade` now downloads packages, verifies signatures and reads package
  metadata in parallel; the transaction commit keeps its original order.
- Checksum-valid cache entries and cached `.sig` files are reused. A failed
  cached signature triggers one fresh download before aborting.
- SHA-256 validation streams files instead of loading them into memory, and
  cached checksums are verified in parallel.
- Repository sync uses ETag/`If-None-Match` (304), downloads `.db` and `.files`
  concurrently, and skips `.files` in the internal sync performed by
  `upgrade`. `--force` now bypasses validators.
- `install` parses remote package metadata in parallel, and packages with
  `.INSTALL` join the parallel extraction batch when scriptlets are skipped.
- `InstalledSnapshot` and per-repository `.db` parsing now run in parallel.
- `xpm check`/`-Qk` verifies packages in parallel, and filesystem conflict
  checks stat targets concurrently.
- New opt-in `parallel_upgrade_extract` setting batches safe upgrades (no
  scriptlets and no configuration backups) while keeping the sequential path
  for anything else.
- Successful signature verifications are cached per package/signature/keyring
  identity, avoiding repeated `gpg` processes for unchanged artifacts. The
  package SHA-256 already checked by the prefetch is reused instead of hashing
  the package again.
- Package resolution and file-conflict detection use indexes instead of
  repeated linear scans, and upgrades read the local database once per phase.

### Fixed

- A conditional `304` is only trusted after the local `.db`/`.files` SHA-256
  matches the checksum recorded when the file was verified.
- Repository validators are tied to the mirror that produced them; switching
  mirrors forces a full download instead of reusing another mirror's ETag.
- A `.db` update marks `.files` as stale, and file queries refresh it
  automatically before answering.
- A parallel `.files` download is published only after the matching `.db` is
  valid; a failed `.db` leaves the previous file list untouched.
- An invalid package signature is reported before package metadata is parsed,
  so a corrupt archive cannot mask the signature error.
- 2026-11-28: fixed upgrade metadata staging so a failed write preserves the previous payload and recorded version (Dex_CS, PR #93).
- Package metadata is written atomically inside the transaction and interrupted
  (`running`) journals are reconciled from the package cache on the next run.
- Upgrade reverse-dependency checks only cover packages affected by the
  transaction.

### Changed

- Split the `xpm` binary crate into focused modules: `app/` for process setup
  (logging and configuration loading) and `commands/` with one module per
  command family. `main.rs` now only wires the process together.
- Split `commands/install` and `commands/upgrade` into explicit `plan` and
  `execute` phases, preserving the existing download, verification, hook,
  journal and transaction order.
- Split `pacman_compat` into `flags`, `rewrite` and per-operation builders under
  `pacman_compat/build/`.
- Split the CLI definitions into `cli/args/` modules grouped by command family.
- Split `xpm-core` into focused module folders: `hooks/`, `transaction/`,
  `alpm_hooks/`, `pacman_conf/`, `depcheck/`, `conflict/`, `resolver/plan/`,
  `repo_sync/`, `repo_db/`, `local_db/`, `config/`, `check/`, `query/`,
  `journal/`, `replace/` and `package/reader/`.
- Split `xpm-makepkg` chroot handling into
  `chroot/{template,clone,prepare,mounts,run,cleanup,util}`.
- Split `xpm-progress` into `render`, `settings`, `parallel`, `operation` and
  `phase` modules.
- Moved inline unit tests into `tests.rs`/`tests/` next to the module they
  cover. No test was removed: the suite reports the same 479 tests before and
  after the refactor.
- Grouped large integration test suites under `tests/<suite>/main.rs` with
  feature modules (`cli_journey`, `cli_pacman_compat_flags`, `cli_query_repair`)
  while keeping the same Cargo test target names.
- Centralized shared helpers: `shell_quote` in `xpm-core/src/shell.rs`,
  interactive confirmations in `commands/common.rs`, and configuration
  discovery/overrides in `app/config.rs`.
- Kept public module paths stable through `pub use` re-exports from each module
  root (`mod.rs`).

### Added

- `docs/en/module-map.md`: per-file source index, a "where do I find…?" table,
  testing conventions and a list of known duplication left for a dedicated
  change.

### Documentation

- Added `ACKNOWLEDGMENTS.md` and a project attribution appendix to `LICENSE`.
- Documented `xpm check --repair` in `xpm --help`, `xpm usage check` and
  `xpm usage commands`.
- Expanded the CLI reference with every command and flag, added a documentation
  index, and refreshed the usage, architecture, module-map, fetch-target and
  README references.
- Moved English references under `docs/en/` and added Spanish versions of every
  guide, including the CLI, fetch targets, generations, resolver and module map.
- Updated `docs/en/architecture.md`, `docs/en/usage.md`,
  `docs/en/overview-and-status.md` and `docs/en/generations.md` to match the new
  layout.
- Documented deferred duplication (archive/compression openers, `sha256_file`,
  local-database readers and the shared install/upgrade pipeline) instead of
  merging it in this refactor.

### Validation

- `scripts/ci-local.sh`, `cargo test --workspace` (507 tests), clippy, release
  build and local install/upgrade sandboxes pass.
- The structural refactor was validated with 486 tests at the time and
  introduced no functional changes.
