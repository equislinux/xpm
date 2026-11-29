# Install and Upgrade Packages with xpm

This short guide explains the standard workflow to install new packages and update already installed packages.

## 1. Refresh Repository Databases

Always sync package metadata first:

```bash
xpm sync
```

## 2. Install Packages

Install one or more packages by name:

```bash
xpm install <package>
xpm install <package1> <package2>
```

Useful install variants:

```bash
xpm install --download-only <package>
xpm install --as-deps <package>
xpm install --as-explicit <package>
```

## 3. Upgrade Installed Packages

Upgrade all installed packages to the latest available versions:

```bash
xpm upgrade
```

Ignore specific packages or groups during upgrade:

```bash
xpm upgrade --ignore <package>
xpm upgrade --ignoregroup <group>
```

Preview or download without committing:

```bash
xpm upgrade --print
xpm upgrade --download-only
```

## 4. Recommended Routine

For normal maintenance, run:

```bash
xpm sync
xpm upgrade
```

## Notes

- Use `--no-confirm` in automation scripts.
- Use `--config`, `--root`, `--dbpath`, and `--cachedir` to run in isolated environments.
- `xpm upgrade` refreshes the sync databases first; running `xpm sync` immediately before is optional.
- For non-root installations (custom `root_dir`), `xpm` creates command shims in `~/.local/bin` and ensures PATH export lines exist in `~/.bashrc` and `~/.zshrc`.
- If the current shell session still does not resolve a newly installed command, run `hash -r` or reload your shell config (`source ~/.zshrc` or `source ~/.bashrc`).
- If the local `files` manifest is corrupted, repair it from `.MTREE` without touching installed files: `xpm check --repair`.
