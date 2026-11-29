# xpm — Architecture

Technical architecture of `xpm`, based on the workspace layout, the crate source under
`crates/`, the README, and the docs in this folder.

---

## Workspace and crates

The repository is a Cargo workspace with four members:

```
xpm/
├── Cargo.toml                  # workspace root (resolver 2, shared deps, version 0.1.1)
├── crates/
│   ├── xpm/                    # binary crate — CLI frontend
│   │   └── src/
│   │       ├── main.rs         # process entry: SIGPIPE, clap, logging, dispatch
│   │       ├── cli/            # clap CLI definitions (commands, aliases, flags)
│   │       ├── app/            # config discovery/overrides and tracing setup
│   │       ├── commands/       # one module per command family
│   │       └── pacman_compat/  # pacman argv translation
│   ├── xpm-core/               # library crate — core logic
│   │   └── src/
│   │       ├── lib.rs          # module root and re-exports
│   │       ├── hooks/          # transaction hooks (extraction, scriptlets, removal)
│   │       ├── transaction/    # plan / prepare / commit engine
│   │       ├── alpm_hooks/     # pacman .hook compatibility
│   │       ├── pacman_conf/    # pacman.conf reader
│   │       ├── resolver/       # SAT-based dependency resolution (resolver/plan/)
│   │       ├── depcheck/       # removal/install-time checks
│   │       ├── conflict/       # file-conflict detection
│   │       ├── repo_sync/      # remote database/package sync
│   │       ├── repo_db/        # sync/.files database parsing
│   │       ├── local_db/       # per-package local database files
│   │       ├── config/         # TOML configuration
│   │       ├── check/          # installed-file verification
│   │       ├── query/          # owner/foreign/unrequired queries
│   │       ├── journal/        # transaction journal
│   │       ├── replace/        # sysupgrade replacements
│   │       ├── package/        # .xp / .pkg.tar.zst readers and parsers
│   │       └── error.rs, repo.rs, signing.rs, ...
│   ├── xpm-makepkg/            # clean source-build orchestration (chroot/)
│   └── xpm-progress/           # terminal progress rendering
├── etc/xpm.conf.example        # example configuration
├── tests/                      # repo database integration tests
├── ROADMAP.md                  # internal development roadmap
└── docs/                       # documentation (this folder)
```

The binary crate (`xpm`) depends on `clap`, `anyhow`, `tracing`, `tracing-subscriber`,
`xpm-core`, and `xpm-makepkg`. All domain logic lives in `xpm-core`; `main.rs` only wires the
process together.

See [`module-map.md`](module-map.md) for the per-file index and the
"where do I find…" table.

## CLI dispatch flow

`main.rs` follows a straight-line pipeline:

1. Parse the CLI with clap (`Cli::parse_from`, after `pacman_compat::rewrite_args`).
2. Initialize `tracing` logging (`app::logging`); verbosity `-v`/`-vv`/`-vvv` maps to
   INFO/DEBUG/TRACE (default WARN). `RUST_LOG` overrides via `EnvFilter`.
3. Load the configuration (`app::config::load`) from `--config` (default `/etc/xpm.conf`); if the
   file is missing the parser falls back to built-in defaults (`load_or_default`).
4. Apply CLI overrides for `--root`/`--sysroot`, `--dbpath`, `--cachedir`, `--no-color`,
   hooks, scriptlets and progress, and relocate default paths into the target root.
5. Dispatch to the handler via `commands::dispatch`, which routes to one module under
   `commands/`.

## Dependency resolution

The resolver lives in `crates/xpm-core/src/resolver/` and delegates all SAT mechanics to the
`resolvo` crate (CDCL, watched literals, unit propagation). xpm supplies the data model and the
`DependencyProvider` implementation. Modules:

| Module | File | Purpose |
|--------|------|---------|
| `version` | `version.rs` | ALPM `vercmp`-compatible version parsing/comparison |
| `dependency` | `dependency.rs` | Dependency constraint parsing and matching |
| `types` | `types.rs` | Package pool and interning bridge to resolvo |
| `provider` | `provider.rs` | `XpmProvider` implementing resolvo `Interner` + `DependencyProvider` |
| `plan/closure` | `plan/closure.rs` | Requirement resolution and dependency ordering |
| `plan/conflicts` | `plan/conflicts.rs` | Solution conflicts against installed packages |
| `plan/sat` | `plan/sat.rs` | Pool interning helpers for solver constraints |

Key types:

- `Version` — parsed ALPM version `[epoch:]pkgver[-pkgrel]`; segment-by-segment comparison
  (numeric vs. alphabetic) matching `vercmp`.
- `Operator` — `Ge (>=)`, `Le (<=)`, `Gt (>)`, `Lt (<)`, `Eq (=)`.
- `DepConstraint` — a parsed dependency such as `glibc>=2.38` (`name`, optional `op`, optional
  `version`); `matches(&Version)` evaluates a candidate.
- `PackageCandidate` — one installable version with `name`, `version`, `depends`, `conflicts`,
  `provides`, `optdepends`.
- `PackagePool` — interning arena mapping names, candidates, version sets, version set unions,
  and strings to resolvo's opaque IDs. Conflicts use `intern_conflict_version_set`, which stores
  the constraint with `negated = true` so resolvo forbids candidates that *do* match.
- `XpmProvider` — feeds the pool into the solver (`filter_candidates`, `get_candidates`,
  `sort_candidates` highest-first, `get_dependencies` mapping `depends` to requirements and
  `conflicts` to constrains).

The README expresses the model as CNF clauses:

| Requirement | CNF clause | Meaning |
|-------------|-----------|---------|
| Dependency | `!foo OR bar` | If `foo` is installed, `bar` must be too |
| Root requirement | `foo` | Target package is mandatory |
| Conflict | `!bar_v1 OR !bar_v2` | Mutually exclusive versions |

The CLI uses the resolver: `commands/install` builds `PackageCandidate` values from the sync
databases and calls `resolve_closure_with_installed`, while `commands/upgrade` builds the upgrade
plan from `read_latest_remote_entries`/`Version::cmp_versions` and resolves replacements with
`resolve_closure`. Library-level details and test coverage are in `docs/RESOLVER.md`.

## Package format

xpm reads `.xp` packages natively and stays compatible with Arch `.pkg.tar.zst`. Both are
`tar.zst` archives (zstd compression; the reader also auto-detects gzip and xz from magic bytes)
containing metadata entries:

| Entry | Content |
|-------|---------|
| `.PKGINFO` | `key = value` metadata: name, version+release, description, URL, build date, size, arch, licenses, `depends`, `makedepends`, `checkdepends`, `optdepends`, `provides`, `conflicts`, `replaces` |
| `.BUILDINFO` | Reproducible build environment record |
| `.MTREE` | File manifest with modes, sizes, and SHA-256 digests (`sha256digest=`) |
| `.INSTALL` | Optional bash scriptlets (`pre_install`, `post_install`, `pre_upgrade`, `post_upgrade`, `pre_remove`, `post_remove`) |

`crates/xpm-core/src/package/reader/` provides `read_metadata`, `list_files`,
`extract_to`, and `read_raw_entry`; the parsers live in `pkginfo.rs`, `buildinfo.rs`, and
`mtree.rs`; shared structs in `types.rs`. `validate.rs` implements post-extraction integrity
validation: extracted files are checked against the `.MTREE` manifest for SHA-256 checksums,
sizes, and file types.

## Repository database and sync

`repo_db.rs` parses ALPM-style repository databases:

- `RepoEntry` — one package with metadata plus optional xpkg extensions: `filename`,
  `sha256sum`, `url`, and a `files` list.
- `SyncDb` / `LocalDb` — parsed sync database and the local installed database.
- `parse_sync_db`, `merge_files_db` — parse the `.db` archive and merge the optional `.files`
  listing.

`repo_sync/` handles remote operations (`db.rs` syncs, `verify.rs` checks signatures/SHA-256,
`download.rs` builds URLs and retries, `transfer.rs` performs a single transfer, `progress.rs`
renders the bar):

- `expand_repo_url` — substitutes `$repo` and `$arch` in mirror URLs.
- `sync_repo_databases` — downloads `<repo>.db` (mandatory) and `<repo>.files` (best effort)
  in parallel from the same mirror, trying mirrors in order with retries.
- HTTP sync sends `ETag`/`If-Modified-Since` validators. A `304` is accepted only after the
  local file matches the SHA-256 recorded when it was verified, and validators are tied to
  the mirror that produced them.
- A changed `.db` marks `.files` as stale; `upgrade` skips `.files` in its internal sync and
  `file-db` refreshes it automatically. `--force` bypasses the validators.
- `verify_remote_signature` / `verify_sha256` — signature and checksum enforcement.
- `package_download_candidates` / `download_first_available` — build candidate URLs for a
  package and download from the first reachable mirror.

Sync databases land under `<db_path>/sync/` (e.g. `/var/lib/xpm/sync/<repo>.db`). The local
database of installed packages lives under `<db_path>/local/<pkg>/` and stores the
`version`, `files`, `depends`, `provides`, `groups`, `reason` and `origin` records.
`local_db::record::write_record` persists the metadata files through staged temporary files
plus renames and writes `version` last, so a reader that sees the new version also sees the
matching dependencies and provides. Upgrades stage the same record before replacing files
through `LocalDbHook::prepare`.

## Signing

`signing.rs` verifies detached OpenPGP signatures through the system `gpg` binary, keeping
the pacman keyring and keyboxd policy authoritative:

- `verify_file` runs `gpg --batch --no-tty --verify <sig> <artifact>` and classifies the
  result as `Good`, `UnknownKey` or `Bad`.
- pacman keyring layouts (`pubring.kbx`, `pubring.gpg`, `trustedkeys.gpg`) are supported;
  xpm does not link a second OpenPGP implementation.
- Successful package verifications are cached in `<artifact>.sig.verified`, keyed by the
  package SHA-256, signature SHA-256 and trust-store identity. The package hash is reused
  from the prefetch instead of hashing the package again.
- `sig_level` and `database_sig_level` control `required`/`optional`/`never` enforcement,
  globally and per repository.

## Transactions and hooks

`transaction/` implements the transaction engine with a plan/prepare/commit lifecycle
(`plan.rs`, `prepare.rs`, `commit.rs`, `execute.rs`, `fast_install.rs`, `lock.rs`, `op.rs`):
installs without scriptlets are extracted in parallel; safe upgrades join the same parallel
batch only when `parallel_upgrade_extract = true` and the package has no scriptlet or
configuration backup.

- `FileLock` — filesystem lock (under the local DB) preventing concurrent xpm operations.
- `TransactionOp` — `Install { pkg_name, pkg_version, pkg_file, reason, origin }`,
  `Remove { pkg_name }`, `Upgrade { ... }`.
- `TransactionState` — `Planning`, `Prepared`, `Committed`, `RolledBack`.
- `Transaction` — collect operations during planning, run pre-flight preparation, then commit;
  failures trigger rollback logic; operations are appended to the log file (default
  `/var/log/xpm.log` under the root).

`hooks/` provides the `Hook` trait and a `HookChain` (`extraction/`, `scriptlet.rs`,
`removal.rs`, `local_db.rs`, `metadata.rs`, `fsutil.rs`). `Hook::prepare` lets a hook stage
state before files change; `LocalDbHook` uses it to stage the metadata record for upgrades
and publish it after extraction, with `version` last. The default chain runs, per operation:

1. `MetadataLoadHook` — validate/load package metadata for the operation.
2. `PreScriptletHook` — run `.INSTALL` pre-scriptlets (`pre_install`, `pre_upgrade`,
   `pre_remove`).
3. `FileExtractionHook` — extract package files with correct ownership. Configuration files
   (`backup` entries) are never silently overwritten: an existing file that differs is kept and
   the new version is written as `<file>.pacnew`; on upgrades, files dropped by the new version
   are removed, preserving modified configs as `<file>.pacsave`. The raw `.MTREE` of each
   install (gzip-wrapped or plain) is stored in the local DB for the next comparison.
4. `FileRemovalHook` — remove tracked files on uninstall (and prune empty directories outside
   system root); modified `backup` files become `.pacsave` unless `--nosave`.
5. `PostScriptletHook` — run `.INSTALL` post-scriptlets (`post_install`, `post_upgrade`,
   `post_remove`).
6. `LocalDbHook` — register/remove the package in the local database. On upgrades the
   record is staged before file replacement and published after extraction; `version` is
   written last, so a reader that sees the new version also sees the matching metadata. On
   installs the same record is written at this point.

Scriptlets run through `/bin/sh` with `XPM_ROOT_DIR`, `XPM_PKG_NAME` and `XPM_PKG_VERSION`
exported. `--scriptlets skip` avoids execution; `require` turns failures into transaction
errors. Parallel extraction disables empty-directory pruning to avoid races between workers.

Around the transaction, `alpm_hooks/` runs pacman-style `.hook` files
(`/usr/share/libalpm/hooks`, `/etc/pacman.d/hooks`, override with
`XPM_ALPM_HOOKS_DIRS`): `Operation`/`Type=Package` glob triggers, `Depends`,
`AbortOnFail` and `NeedsTargets`; pre-hook failures abort when flagged. Hooks that
query installed packages through `pacman -Q...` (for example mkinitcpio) run with a
temporary `pacman` query shim backed by xpm's local database; xpm never writes
pacman's local database. `import-pacman` is a read-only, one-way migration.

The generation integration lives in `journal.rs`/`generations.rs`/`rollback.rs`:
journals link the generation current after the post hooks, `diff` reads a
generation's `packages.tsv`, and `rollback` inverts a successful journal using
the package cache (`cache.rs`).

`journal/recovery.rs` reconciles journals left in `running` state by a crash: at the
start of the next transaction (under the transaction lock) it repairs the metadata of
packages whose installed version already matches the journal target, using the cached
package file and its checksum. Those journals are finalized as `recovered`; entries whose
package is no longer cached are reported and finalized as `failed` without touching the
existing records.

## Configuration

`/etc/xpm.conf` is a TOML file with `[options]` and one `[[repo]]` block per predefined
repository. Defaults come from `config.rs` and `etc/xpm.conf.example`:

```toml
[options]
root_dir = "/"
db_path = "/var/lib/xpm/"
cache_dir = "/var/cache/xpm/pkg/"
log_file = "/var/log/xpm.log"
gpg_dir = "/etc/xpm/gnupg/"     # code default
sig_level = "optional"               # optional | required | never
color = true
parallel_downloads = 10            # default
# parallel_upgrade_extract = false # opt-in safe-upgrade extraction
check_space = true
alpm_hooks = true                    # false skips pacman-style .hook files
# database_sig_level = "optional"    # falls back to sig_level
# scriptlet_mode = "auto"            # auto | skip | require
# shell_integration = false          # ~/.local/bin shims for non-root roots
# architecture = "x86_64"            # auto-detected if unset
# hold_pkg = ["linux"]
# ignore_pkg = [...]
# ignore_group = [...]

[[repo]]
name = "x"
server = ["https://equislinux.github.io/x-repo/x/$arch"]
# sig_level = "required"             # optional per-repo override
```

Notes:

- If the file does not exist, xpm falls back to built-in defaults (`XpmConfig::default`), whose
  single repository is `x` at `https://equislinux.github.io/x-repo/x/$arch`.
- The GPG directory resolves through `effective_gpg_dir()`: the configured `gpg_dir` when it
  exists, then the native `/etc/xpm/gnupg`. Pacman's keyring is used only when it is
  configured explicitly.
- Config validation rejects `parallel_downloads = 0`, empty repository names, and repositories
  without servers.
- `sig_level` can be set globally or per repository; the per-repo value wins when present.
- User-added repositories are stored individually in `/etc/xpm.d/<name>.toml` and managed with
  `xpm repo add/remove/list`.
- URL variables `$repo` and `$arch` are substituted at fetch time.

## Repository hosting

The default repository is hosted on GitHub Pages at `equislinux.github.io/x-repo` and is reachable as
a static file tree; xpm therefore supports any HTTP-based static file server (VPS migration is
transparent). Predefined mirror order in config decides package priority (first repository that
provides a package wins); within a repository, mirrors are tried in order until one succeeds.

## External dependencies (workspace)

| Area | Crates |
|------|--------|
| CLI | `clap` 4 |
| Serialization | `serde` 1, `serde_json` 1, `toml` 0.8 |
| Errors | `anyhow` 1, `thiserror` 2 |
| Resolution | `resolvo` 0.10 |
| Archive/compression | `tar` 0.4, `zstd` 0.13, `flate2` 1, `xz2` 0.1 |
| Crypto/integrity | `sha2` 0.10, `md-5` 0.10; OpenPGP via the system `gpg` |
| System/globbing | `libc` 0.2, `glob` 0.3 |
| Logging | `tracing` 0.1, `tracing-subscriber` 0.3 |
| Network | `reqwest` 0.12 (blocking, rustls-tls) |
| Progress | `xpm-progress` (workspace) |

Signatures require the `gpg` binary at runtime; xpm does not link an OpenPGP C library.

## References

- Source tree index and "where do I find…": [`module-map.md`](module-map.md)
- Resolver details and test coverage: [`../RESOLVER.md`](../RESOLVER.md)
- Fetch targets and endpoints: [`../FETCH_TARGETS.md`](../FETCH_TARGETS.md)
- Integration with xpkg: [`../INTEGRATION.md`](../INTEGRATION.md)
- Example config: [`../../etc/xpm.conf.example`](../../etc/xpm.conf.example)
