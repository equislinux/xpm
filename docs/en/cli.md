# xpm CLI Reference

Complete reference for all xpm commands, flags, aliases, and invocation patterns.

## Contents

- [Global flags](#global-flags)
- [Commands](#commands) — sync, install, remove, upgrade, import-pacman, check,
  history, rollback, diff, query, search, info, files, repo, usage, build,
  bootstrap, mark, deptest, groups, list, clean, file-db, kavrion
- [Configuration](#configuration)
- [Pacman compatibility](#pacman-compatibility-matrix)
- [Progress bars](#progress-bars)
- [Environment variables](#environment-variables)
- [Exit codes](#exit-codes)
- [See also](#see-also)

---

## Global Flags

These flags can be used with any subcommand.

| Flag | Short | Value | Description |
|------|-------|-------|-------------|
| `--config` | `-c` | `PATH` | Path to configuration file (default: `/etc/xpm.conf`) |
| `--verbose` | `-v` | — | Increase verbosity (`-v`, `-vv`, `-vvv`) |
| `--no-confirm` | — | — | Suppress confirmation prompts (alias: `--noconfirm`) |
| `--root` | `-r` | `PATH` | Alternative installation root directory |
| `--sysroot` | — | `PATH` | Operate on a mounted guest system (root, database and cache paths) |
| `--dbpath` | `-b` | `PATH` | Alternative database directory |
| `--cachedir` | — | `PATH` | Alternative cache directory |
| `--no-color` | — | — | Disable colored output |
| `--no-alpm-hooks` | — | — | Skip pacman-style ALPM `.hook` execution for this transaction |
| `--shell-integration` | — | — | Enable `~/.local/bin` shims and rc edits for non-root installs |
| `--no-shell-integration` | — | — | Disable shell integration (default; compatibility flag) |
| `--scriptlets` | — | `MODE` | Scriptlet policy: `auto`, `skip` or `require` |
| `--noscriptlet` | — | — | Alias for `--scriptlets skip` |
| `--noprogressbar` | — | — | Disable progress rendering (hidden compatibility flag) |
| `--no-pacman-mirror` | — | — | Hidden deprecated no-op |
| `--version` | `-V` | — | Print the xpm version |
| `--help` | `-h` | — | Print help |

---

## Commands

### `sync` — Synchronize Package Databases

Refresh package databases from configured repositories. `.db` is mandatory and
`.files` is best effort.

```bash
xpm sync [OPTIONS]
xpm Sy [OPTIONS]          # pacman-style alias
```

| Flag | Short | Description |
|------|-------|-------------|
| `--force` | `-f` | Bypass ETag/If-Modified-Since validators and download both databases |

Sync behavior:

- `.db` and `.files` are downloaded in parallel from the same mirror.
- HTTP sync sends `If-None-Match`/`If-Modified-Since`. A `304` is only accepted
  after the local file matches the SHA-256 recorded when it was verified.
- Validators are tied to the mirror that produced them; changing mirrors forces
  a full download.
- A changed `.db` marks `.files` as stale. `upgrade` skips `.files` in its
  internal sync; `xpm file-db` refreshes it automatically when stale.
- `.files` failures keep the previous file list and do not fail the sync.

**Examples:**

```bash
xpm sync                  # Sync all databases
xpm sync --force          # Force full refresh
xpm Sy -f                 # Same as above, pacman-style
```

---

### `install` — Install Packages

Install one or more packages from sync databases. Dependencies are resolved with the SAT
solver. Arguments that point to an existing `.xp` or `.pkg.tar.*` archive (including
`.pkg.tar.zst`) are installed straight from disk (`origin=local`) and may be mixed with
repository package names (`name`, `name=version` or `name>=version`).

```bash
xpm install <PACKAGES>... [OPTIONS]
xpm S <PACKAGES>... [OPTIONS]    # pacman-style alias
```

| Flag | Short | Description |
|------|-------|-------------|
| `--download-only` | `-w` | Download packages without installing |
| `--as-deps` | — | Mark packages as dependencies |
| `--as-explicit` | — | Mark packages as explicitly installed |
| `--needed` | — | Skip packages already installed at the same version |
| `--no-optional` | — | Compatibility flag; optional dependencies are not installed automatically |
| `--print` | `-p` | Print the resolved plan without downloading or installing |
| `--overwrite` | — | Allow conflicting files matching PATTERN (repeatable, `!` negates) |
| `--ignoregroup` | — | Accepted for pacman compatibility; only `xpm upgrade` applies it |
| `--assume-installed` | — | Assume `PKG=VER` is installed during dependency resolution |
| `--force` | — | Override kernel policy `block` rules for this install (never `deny`) |

**Examples:**

```bash
xpm install firefox               # Install single package
xpm install vim neovim tmux       # Install multiple packages
xpm S -w linux linux-headers      # Download only
xpm install --as-deps libfoo      # Install as dependency
```

---

### `remove` — Remove Packages

Remove installed packages from the system.

```bash
xpm remove <PACKAGES>... [OPTIONS]
xpm R <PACKAGES>... [OPTIONS]    # pacman-style alias
```

| Flag | Short | Description |
|------|-------|-------------|
| `--recursive` | `-s` | Remove unneeded dependencies; repeat (`-ss`) to include explicit ones |
| `--nodeps` | `-d` | Ignore dependency versions (`-d`) or all dependency checks (`-dd`) |
| `--cascade` | — | Remove packages that depend on the targets (`-Rc`) |
| `--unneeded` | `-u` | Keep targets still required by another package (`-Ru`) |
| `--nosave` | `-n` | Remove configuration files (purge) |
| `--force` | — | Remove protected packages and override kernel policy `protect` rules (never `deny`) |

**Examples:**

```bash
xpm remove firefox                # Remove single package
xpm R -s vim                      # Remove with unused deps
xpm remove -n --recursive pkg     # Purge with deps
```

---

### `upgrade` — System Upgrade

Upgrade all installed packages to their latest versions.

```bash
xpm upgrade [OPTIONS]
xpm Su [OPTIONS]          # pacman-style alias
```

| Flag | Short | Description |
|------|-------|-------------|
| `--force` | — | Force reinstall of up-to-date packages and override kernel policy `block` rules |
| `--ignore` | — | Skip specific packages (repeatable) |
| `--print` | `-p` | Print the upgrade plan without downloading or installing |
| `--download-only` | `-w` | Download packages without committing the upgrade |
| `--overwrite` | — | Allow conflicting files matching PATTERN (repeatable, `!` negates) |
| `--ignoregroup` | — | Ignore upgrades for packages in GROUP (repeatable) |
| `--assume-installed` | — | Assume `PKG=VER` is installed during dependency resolution |

**Examples:**

```bash
xpm upgrade                       # Full system upgrade
xpm Su --ignore linux             # Upgrade, skip linux
xpm upgrade --ignore pkg1 --ignore pkg2
```

---

### `import-pacman` — Adopt pacman's Local Database

Import installed packages from pacman's local database into the xpm local
database. Pacman's database is not modified.

```bash
xpm import-pacman [--from /var/lib/pacman/local] [--force]
```

| Flag | Description |
|------|-------------|
| `--from PATH` | pacman local database directory (default `/var/lib/pacman/local`) |
| `--force` | Overwrite entries that already exist |

xpm never writes pacman's local database during normal operations. The
`import-pacman` command is a one-way migration; ALPM hooks that query
`pacman -Q...` run with a temporary query shim backed by xpm's database.

---

### `check` — Verify or Repair Installed Files

Verify installed files against the local database, or rebuild a corrupted
`files` manifest from the package's stored `.MTREE`. Repairing manifests does
not touch installed files.

```bash
xpm check [--full] [PACKAGE...]
xpm check --repair [PACKAGE...]
xpm Qk [--full] [PACKAGE...]
```

| Flag | Description |
|------|-------------|
| `--full` | Also verify `.MTREE` hashes, modes and symlink targets |
| `--repair` | Rewrite `files` manifests from `.MTREE` (cannot be combined with `--full`) |

---

### `history` — Transaction Journal

Show the recorded transactions, newest first. Every `install`, `remove`,
`upgrade` and `rollback` writes a JSON entry under
`<db_path>/journal/<epoch>-<pid>.json` before touching the filesystem and
finalizes it as `ok`/`failed` after the commit. Each package entry records
`repo`/`sha256`/`source` provenance, and finished transactions link the
generation that was current when they ended (`generation`, shown as
`gen:NNNN` in the summary; read from `<state>/current`, `X_GEN_STATE`
override). `pre-transaction.d`/`post-transaction.d` hooks (default
`/usr/lib/xpm/hooks`, override with `XPM_HOOKS_DIR`) run around it with
`XPM_ROOT_DIR`, `XPM_ACTION`, `XPM_JOURNAL`, `XPM_PKG_NAMES` and
`XPM_PKG_VERSIONS`; the pacman-style ALPM hooks under
`/usr/share/libalpm/hooks` and `/etc/pacman.d/hooks` run as well. See
`generations.md`.

```bash
xpm history [OPTIONS]
```

| Flag | Description |
|------|-------------|
| `--json` | Emit one JSON object per transaction (machine consumption) |

**Examples:**

```bash
xpm history                # Human summary (ISO-8601 timestamps)
xpm history --json         # One JSON line per transaction
```

Transactions left in `running` state (for example after a crash) stay in the
journal as evidence. The next `install`/`upgrade`/`remove`/`rollback` reconciles
them before doing anything else: package metadata is rebuilt from the cached
package file and the journal is finalized as `recovered` (or `failed` when the
package is no longer cached). `rollback` still handles the package-level revert
and the generation layer (`x gen rollback`) the whole-system one.

---

### `rollback` — Undo the Last Transaction

Compute the inverse of the newest successful transaction and replay it using
the local package cache: installs are undone with removals; removals and
upgrades with reinstalls of the recorded old versions
(`<cache_dir>/name-version-*.{xp,pkg.tar.zst}`). If any package file is no
longer cached the plan aborts **before** changing anything and points to
`xpm install name=version`. Package-level only: whole-system recovery remains
`x gen rollback`.

```bash
xpm rollback [OPTIONS]
```

| Flag | Description |
|------|-------------|
| `--last` | Undo the newest successful transaction (default) |
| `--journal <ID>` | Undo a specific journal id (see `xpm history`) |
| `--dry-run` | Print the inverse plan without changing anything |

**Examples:**

```bash
xpm rollback --dry-run            # Show what would be undone
xpm rollback --last               # Undo the last transaction
xpm rollback --journal 1727900000-1234
```

---

### `diff` — Compare Against a Generation

Compare the live local database against the `packages.tsv` capture of a
generation (`<state>/generations/<id>/packages.tsv`) and report added,
removed and changed packages. Use `current` for the default generation read
from `<state>/current`. The state directory is `<root>/var/lib/x` unless
`X_GEN_STATE` overrides it; unreadable root-only state produces a clear error.

```bash
xpm diff <GENERATION> [OPTIONS]
```

| Flag | Description |
|------|-------------|
| `--json` | Emit the diff as a single JSON object |

**Examples:**

```bash
xpm diff 0003
xpm diff current --json
```

---

### `query` — Query Local Database

Query the local package database for installed packages.

```bash
xpm query [FILTER] [OPTIONS]
xpm Q [FILTER] [OPTIONS]         # pacman-style alias
```

| Flag | Short | Description |
|------|-------|-------------|
| `--format` | — | Output format: `plain` (default) or `tsv` |
| `--explicit` | `-e` | List only explicitly installed packages |
| `--deps` | `-d` | List only packages installed as dependencies |
| `--search` | — | Treat `FILTER` as a substring instead of an exact name |
| `--quiet` | `-q` | Print package names only |
| `--owner` | — | Find the installed package that owns `PATH` |
| `--foreign` | `-m` | List packages absent from every configured sync database |
| `--native` | `-n` | List packages present in a configured sync database |
| `--file` | — | Query a package file instead of the local database |
| `--changelog` | — | Show the changelog stored for an installed package |
| `--unrequired` | — | List packages no other installed package directly requires |
| `--orphans` | `-t` | List orphan packages (no longer required) |
| `--upgrades` | `-u` | List outdated packages |

**Positional Arguments:**

| Argument | Description |
|----------|-------------|
| `FILTER` | Optional package name filter (exact by default) |

**Examples:**

```bash
xpm query                         # List all installed packages
xpm Q -e                          # List explicit packages only
xpm query --orphans               # Find orphan packages
xpm Q -u                          # List upgradeable packages
xpm query vim                     # Filter by name
```

---

### `search` — Search Packages

Search for packages in sync or local databases.

```bash
xpm search <QUERY> [OPTIONS]
xpm Ss <QUERY> [OPTIONS]         # pacman-style alias
```

| Flag | Short | Description |
|------|-------|-------------|
| `--local` | `-l` | Search in local database instead of sync |

**Examples:**

```bash
xpm search firefox                # Search sync database
xpm Ss "text editor"              # Search by description
xpm search --local vim            # Search installed packages
```

---

### `info` — Package Information

Display detailed information about an installed package: name, version,
install reason (`explicit`/`dep`) and origin repository. When the sync
database is available, the repository description and dependencies are
added (highest-priority repository wins, same order as `xpm query
--upgrades`). For packages that are not installed, the sync entry alone is
shown.

```bash
xpm info <PACKAGE> [OPTIONS]
xpm Si <PACKAGE> [OPTIONS]       # pacman-style alias
```

| Flag | Short | Description |
|------|-------|-------------|
| `--local` | `-l` | Query the local database only (no sync enrichment) |

**Examples:**

```bash
xpm info linux                    # Local info + sync description/deps
xpm Si firefox                    # Same, pacman-style
xpm info --local vim              # Installed metadata only
```

**Output (installed package):**

```
Name            : kitty
Version         : 0.44.0-1
Install Reason  : explicit
Origin          : x
Repository      : x
Description     : A cross-platform, fast, feature full, GPU based terminal emulator
Depends On      : glfw  libglvnd  wayland
```

Legacy installs without `reason`/`origin` files default to `explicit` and
`unknown` instead of failing.

---

### `files` — List Package Files

List all files owned by an installed package, read from
`<db_path>/local/<pkg>/files`. The manifest is pacman-compatible: it is
derived from the package's `.MTREE`, so it includes directories (trailing
`/`) and symlinks. This is the same manifest consumed by
`x gen restore --pkg`.

```bash
xpm files <PACKAGE>
xpm Ql <PACKAGE>                 # pacman-style alias
```

**Examples:**

```bash
xpm files bash                    # List files in bash package
xpm Ql linux                      # pacman-style
```

**Output:**

```
usr/
usr/bin/
usr/bin/bash
```

---

### `repo` — Repository Management

Manage package repositories (add, remove, list).

```bash
xpm repo <ACTION>
```

#### `repo list`

List all active repositories (predefined + user-added).

```bash
xpm repo list
```

#### `repo add`

Add a temporary user repository.

```bash
xpm repo add <NAME> <URL>
```

| Argument | Description |
|----------|-------------|
| `NAME` | Repository identifier (e.g., `my-repo`) |
| `URL` | Mirror URL (e.g., `https://example.com/repo/os/x86_64`) |

**Examples:**

```bash
xpm repo add chaotic-aur https://cdn-mirror.chaotic.cx/$repo/$arch
xpm repo add x-repo https://equislinux.github.io/x-repo/$arch
```

#### `repo remove`

Remove a user-added repository.

```bash
xpm repo remove <NAME>
```

---

### `usage` — Detailed Help

Display detailed help information.

```bash
xpm usage [TOPIC]
```

| Topic | Description |
|-------|-------------|
| (none) | General overview and quick reference |
| `commands` | List all available commands |
| `config` | Configuration file format and options |
| `repos` | Repository configuration and management |
| `<command>` | Detailed help for a specific command |

**Examples:**

```bash
xpm usage                         # General help
xpm usage install                 # Extended help for install
xpm usage config                  # Configuration help
xpm usage repos                   # Repository help
xpm help check                    # clap help for a subcommand
xpm check --help                  # same clap help from the subcommand
```

---

### `build` — Build Source Packages

Build a source package with `makepkg` through `xpm-makepkg` and collect the
artifacts.

```bash
xpm build [DIR] [OPTIONS] [-- MAKEPKG_ARGS...]
```

`DIR` is a directory containing `PKGBUILD` (default: `.`).

| Flag | Value | Description |
|------|-------|-------------|
| `--pkgdest` | `PATH` | Output directory (default: `<DIR>/.xpm-packages`) |
| `--srcdest` | `PATH` | makepkg source cache |
| `--builddir` | `PATH` | makepkg build directory |
| `--nocheck` | — | Skip the `check()` function |
| `--clean` | — | Remove existing package files from `--pkgdest` first |
| `--chroot` | — | Build in a clean chroot |
| `--chroot-dir` | `PATH` | Shared chroot template directory (default: `/var/lib/archbuild/xpm-aur`) |
| `--chroot-install` | `PKG` | Install an official package into the chroot (repeatable) |
| `--nodeps` | — | Pass `--nodeps` to makepkg; install dependencies yourself |
| `--chroot-refresh` | — | Force a template refresh |
| `--chroot-ttl` | `DAYS` | Maximum template age (default: 7; 0 = every build) |
| `--preinstall` | `PKG` | Install a local package into the chroot (repeatable) |
| `--install` | — | Install the built packages with xpm |
| `--as-deps` / `--as-explicit` | — | Install reason for `--install` |
| `--json` | `PATH` | Write the build result as JSON |
| `--` | | Pass the remaining arguments to makepkg |

**Examples:**

```bash
xpm build .
xpm build ./pkg --chroot --install
xpm build --json result.json -- --skippgpcheck
```

---

### `bootstrap` — Bootstrap an Empty Root

Install the base system into the configured root without pacman or pacstrap.
The filesystem, `/bin/bash` and the keyring are prepared first; additional
packages are installed with the normal transaction engine.

```bash
xpm bootstrap [PACKAGES]...
```

`PACKAGES` defaults to `base-devel`. The target root comes from `--root` or
`root_dir` in the configuration.

**Examples:**

```bash
xpm --root /mnt bootstrap
xpm --root /mnt bootstrap base linux linux-firmware
```

---

### `mark` — Change Install Reason

Change an installed package between `explicit` and `dep` without reinstalling
it.

```bash
xpm mark --as-deps <PACKAGES>...
xpm mark --as-explicit <PACKAGES>...
xpm D --as-deps <PACKAGES>...
```

At least one of `--as-deps` or `--as-explicit` is required.

---

### `deptest` — Test Dependency Specifications

Check whether dependency specifications are satisfied by installed packages.

```bash
xpm deptest <DEPENDENCIES>...
xpm T <DEPENDENCIES>...
```

**Examples:**

```bash
xpm deptest glibc>=2.39 bash
xpm T libfoo.so=1-64
```

---

### `groups` — List Package Groups

List package groups and their members from the sync or local databases.

```bash
xpm groups [GROUP] [OPTIONS]
```

| Flag | Short | Description |
|------|-------|-------------|
| `--local` | — | Use the local database instead of sync databases |
| `--quiet` | `-q` | Print package names only |
| `--names` | — | With no group, print group names instead of members |

---

### `list` — List Available Packages

List packages from the sync databases, optionally restricted to one
repository.

```bash
xpm list [REPO] [OPTIONS]
```

| Flag | Short | Description |
|------|-------|-------------|
| `--quiet` | `-q` | Print package names only |

---

### `clean` — Remove Cached Package Files

Remove package files from the cache. Without `--all`, only files whose
name/version is not currently installed are removed.

```bash
xpm clean [--all]
```

| Flag | Description |
|------|-------------|
| `--all` | Remove every cached package file, including installed versions |

**Examples:**

```bash
xpm clean           # Remove non-installed cached packages
xpm clean --all     # Empty the package cache
```

---

### `file-db` — Query Sync File Databases

Search file paths in the sync `.files` databases, or list files owned by a
package name.

```bash
xpm file-db [OPTIONS] [TARGETS]...
xpm -F [OPTIONS] [TARGETS]...
```

| Flag | Short | Description |
|------|-------|-------------|
| `--refresh` | `-y` | Refresh databases first; repeat (`-yy`) to force |
| `--list` | `-l` | Treat targets as package names and list their files |
| `--quiet` | `-q` | Print `repo/package` only |
| `--repo` | — | Restrict results to one repository |

When the local `.files` database is stale (for example after an `upgrade`), the
command refreshes it automatically before answering.

**Examples:**

```bash
xpm -F usr/bin/bash
xpm -Fy usr/bin/bash
xpm -Fl bash
xpm -Fq usr/bin/bash
```

---

### `kavrion` — Kavrion Policy, Profiles and Modules

Inspect the Kavrion kernel policy, the active profile, the `linux` provider and
the installed KMA modules. Every command honours the global `--root` and
configuration paths. `profile` and `modules index` are the only mutating
operations.

Kavrion integration is opt-in: a generic xpm does not load the policy, filter
candidates, block `linux`, skip scriptlets/hooks or run Kavrion actions. The
mode is enabled by `XPM_KAVRION=1`, by defining
`XPM_KERNEL_POLICY`/`XPM_KAVRION_PROFILE`, by `<root>/etc/kavrion/profile`, or
by the `<root>/usr/share/kavrion/kernel-policy/policy.toml` file;
`XPM_KAVRION=0` disables it explicitly. The commands below remain available for
diagnostics when it is disabled, and `status` reports `enabled`/`activation`.

```bash
xpm kavrion status [--json]
xpm kavrion profile [NAME] [--dry-run] [--json]
xpm kavrion policy [show|check|rules] [--json]
xpm kavrion modules [list|index|check] [--json]
xpm kavrion providers [--json]
```

| Subcommand | Description |
|------------|-------------|
| `status` | `enabled`/`activation`, active profile, policy path/state, provider, module count and protected packages |
| `profile` | Query, dry-run or atomically change `<root>/etc/kavrion/profile`; validates the name against the policy |
| `policy` | `show` (default), `check` (exit 1 on invalid policy) or `rules` |
| `modules` | `list` (default), `index` (atomic, idempotent `modules.dep`) or `check` (metadata, kernel and ABI) |
| `providers` | `linux` -> provider mapping plus blocked kernels and patterns |

```bash
xpm kavrion status
xpm kavrion profile arch-compat --dry-run
xpm kavrion policy check
xpm kavrion modules check --json
xpm kavrion modules index
xpm kavrion providers --json
```

Module packages install `<kernel>/<name>.kmod` and `<kernel>/<name>.toml` under
`/usr/lib/kavrion/modules`. The index writes one stable line per module:
`name<TAB>version<TAB>kernel<TAB>kernel/name.kmod`. See
[Kavrion integration](kavrion-integration.md) for the metadata schema,
validation rules and versioned-`linux` diagnostics.

## Configuration

`/etc/xpm.conf` is TOML. The full example is
[`etc/xpm.conf.example`](../../etc/xpm.conf.example).

| Option | Default | Description |
|--------|---------|-------------|
| `root_dir` | `/` | Installation root |
| `db_path` | `/var/lib/xpm/` | Local and sync databases |
| `cache_dir` | `/var/cache/xpm/pkg/` | Package cache |
| `log_file` | `/var/log/xpm.log` | Transaction log |
| `gpg_dir` | `/etc/xpm/gnupg/` | Keyring directory |
| `hold_pkg` | `[]` | Packages never upgraded |
| `ignore_pkg` | `[]` | Packages skipped during upgrades |
| `ignore_group` | `[]` | Groups skipped during upgrades |
| `architecture` | auto-detected | Target architecture |
| `sig_level` | `optional` | Package signatures: `required` / `optional` / `never` |
| `database_sig_level` | falls back to `sig_level` | Database signatures |
| `color` | `true` | Colored output |
| `parallel_downloads` | `10` | Concurrent downloads |
| `parallel_upgrade_extract` | `false` | Opt-in parallel extraction of safe upgrades |
| `check_space` | `true` | Check available disk space |
| `alpm_hooks` | `true` | Run pacman-style ALPM hooks |
| `shell_integration` | `false` | Create `~/.local/bin` shims for non-root roots |
| `scriptlet_mode` | `auto` | Scriptlets: `auto` / `skip` / `require` |

Each `[[repo]]` block accepts `name`, an ordered `server` list (`$repo` and
`$arch` are expanded), and optional `sig_level` / `database_sig_level`
overrides. The first repository that provides a package wins; mirror order
inside a repository is preference/failover order.

---

## Pacman Compatibility Matrix

xpm accepts the native command names and the short pacman-style aliases. The
matrix covers the main mappings; see `xpm --help` for the complete command
list.

| xpm command | Pacman equivalent | Notes |
|-------------|-------------------|-------|
| `xpm sync` / `xpm Sy` | `pacman -Sy` | Sync databases |
| `xpm install <pkg>` / `xpm S` | `pacman -S` | Install packages |
| `xpm install --needed` | `pacman -S --needed` | Skip up-to-date packages |
| `xpm install -w` | `pacman -Sw` | Download only |
| `xpm upgrade` / `xpm Su` | `pacman -Su` | Upgrade installed packages |
| `xpm upgrade -w` | `pacman -Suw` | Download upgrades only |
| `xpm remove` / `xpm R` | `pacman -R` | Remove packages |
| `xpm remove -s` | `pacman -Rs` | Remove unneeded dependencies |
| `xpm remove --cascade` | `pacman -Rc` | Remove dependent packages |
| `xpm remove -u` | `pacman -Ru` | Keep still-required targets |
| `xpm remove -n` | `pacman -Rn` | Purge configuration files |
| `xpm import-pacman` | `pacman -Q` migration | One-way local DB import |
| `xpm check` / `xpm Qk` | `pacman -Qk` | Verify installed files |
| `xpm check --full` | `pacman -Qkk` | Verify hashes, modes and links |
| `xpm check --repair` | — | Rebuild corrupted `files` manifests |
| `xpm mark` / `xpm D` | `pacman -D` | Change install reason |
| `xpm deptest` / `xpm T` | `pacman -T` | Test dependency specs |
| `xpm file-db` / `xpm -F` | `pacman -F` | Query sync file databases |
| `xpm list` / `xpm -Sl` | `pacman -Sl` | List sync packages |
| `xpm groups` / `xpm -Sg` | `pacman -Sg` | List package groups |
| `xpm clean` / `xpm -Sc` | `pacman -Sc` | Remove non-installed cached packages |
| `xpm clean --all` / `xpm -Scc` | `pacman -Scc` | Remove all cached packages |
| `xpm query` / `xpm Q` | `pacman -Q` | Query local database |
| `xpm query -e` | `pacman -Qe` | Explicit packages |
| `xpm query -d` | `pacman -Qd` | Dependency packages |
| `xpm query -u` | `pacman -Qu` | Upgradeable packages |
| `xpm query --owner PATH` | `pacman -Qo` | Find the owner of a path |
| `xpm query --foreign` | `pacman -Qm` | Foreign packages |
| `xpm query --native` | `pacman -Qn` | Native packages |
| `xpm query --file PATH` | `pacman -Qp` | Query a package file |
| `xpm query --changelog` | `pacman -Qc` | Installed changelog |
| `xpm query --unrequired` | `pacman -Qt` | Unrequired packages |
| `xpm query --orphans` | `pacman -Qdt` | Orphan packages |
| `xpm search` / `xpm Ss` | `pacman -Ss` | Search sync databases |
| `xpm info` / `xpm Si` | `pacman -Si` | Package information |
| `xpm files` / `xpm Ql` | `pacman -Ql` | List package files |

xpm-only commands with no direct pacman equivalent: `build`, `bootstrap`,
`history`, `rollback`, `diff` and `usage`. `xpm build`/`bootstrap` are
source-build and root-bootstrap entry points; `repo` manages xpm repositories.

Configuration-file handling follows pacman: `.PKGINFO` `backup` entries get
`.pacnew` on install/upgrade and `.pacsave` on removal (`--nosave` disables the
latter).

---

## Progress Bars

Progress is rendered per phase, never as one combined
`download | verify | extract` line:

| Phase | Fill | Example |
|------|------|---------|
| Downloads (per package and aggregate) | `x` | `[xxxxxxxxxx----------]` |
| Verification | `/` | `Verifying signatures [//////////----------]` |
| Install/upgrade | `/` | `Installing packages [//////////----------]` |
| Removal | `/` | `Removing packages [//////////----------]` |
| xpm-aur sync/resolve | `x` | `[xxxxxxxxxx----------]` |
| xpm-aur checkout/build/install | `/` | `[//////////----------]` |

`--noprogressbar` (pacman-compatible) and `XPM_NO_PROGRESS=1` disable
rendering.

## Environment Variables

| Variable | Description |
|----------|-------------|
| `XPM_KAVRION` | `1` forces Kavrion mode, `0` disables it; unset uses root/profile detection |
| `XPM_KERNEL_POLICY` | Explicit policy file; defining it enables Kavrion mode |
| `XPM_KERNEL_POLICY_DIR` | Overlay directory for the active policy (default `<root>/etc/kavrion/kernel-policy.d`) |
| `XPM_KAVRION_PROFILE` | Active profile override; defining it enables Kavrion mode |
| `XPM_HOOKS_DIR` | Override the transaction-hook root (default `/usr/lib/xpm/hooks`) |
| `XPM_ALPM_HOOKS_DIRS` | Colon-separated ALPM `.hook` directories (default `/usr/share/libalpm/hooks:/etc/pacman.d/hooks`) |
| `XPM_PACMAN_SHIM` | Set to `0` to disable the temporary pacman query shim used by ALPM hooks |
| `XPM_ALPM_HOOKS_NO_CHROOT` | Set to `1` to run ALPM hooks without chrooting into `--root` |
| `XPM_EXTRACT_WORKERS` | Override the extraction worker cap (default: `min(available CPUs, 8)`) |
| `XPM_NO_PROGRESS` | Disable progress rendering (`1`) |
| `X_GEN_STATE` | Generations state directory (default `<root>/var/lib/x`) used by `history`/`diff` |
| `RUST_LOG` | Set logging verbosity (e.g., `debug`, `trace`) |
| `http_proxy` / `https_proxy` / `no_proxy` | Proxy configuration honored by the HTTP client |

`XPM_CONFIG`, `XPM_CACHE_DIR` and `NO_COLOR` are not currently read by xpm;
use `--config`, `--cachedir` and `--no-color` instead.

---

## Exit Codes

| Code | Description |
|------|-------------|
| `0` | Success |
| `1` | Runtime failure (not found, resolver/conflict, signature, transaction, check failure, etc.) |
| `2` | Invalid arguments or CLI usage (clap) |

xpm currently emits `0`, `1` and `2`; treat any other code as a failure.

---

## See Also

- [Documentation index](README.md)
- [Usage guide (English)](usage.md) / [Guía de uso (Español)](../es/usage.md)
- [Architecture (English)](architecture.md) / [Arquitectura (Español)](../es/architecture.md)
- [Configuration Reference](../../etc/xpm.conf.example)
- [Fetch Targets](fetch-targets.md)
- [ROADMAP](../../ROADMAP.md)
