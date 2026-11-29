# Contributing to xpm

Thank you for your interest in contributing to xpm! This document provides
guidelines to help you get started.

## Branches and pull requests

- **`dev` is the integration branch.** Create every working branch from `dev`,
  not from `main`.
- **All pull requests must target `dev`.** Do not open pull requests against
  `main`.
- Keep branches short-lived. Before opening or updating a pull request, sync
  your branch with `origin/dev` to avoid collisions.
- Keep each pull request focused on one logical change and include the tests or
  validation you ran.

## Getting Started

1. Fork the repository on GitHub.
2. Clone your fork and check out `dev`:
   ```bash
   git clone https://github.com/<your-user>/xpm.git
   cd xpm
   git checkout dev
   git pull origin dev
   ```
3. Create a feature branch from `dev`:
   ```bash
   git checkout -b feature/my-change
   ```
4. Make your changes, then build and test:
   ```bash
   cargo build --workspace
   cargo test --workspace
   cargo clippy --workspace --all-targets -- -D warnings
   cargo fmt --all -- --check
   ```
5. Commit and push your branch, then open a Pull Request with **base `dev`**.

## Development Setup

- **Rust 2021 edition** (current stable toolchain)
- **Workspace:**
  - `crates/xpm` — CLI frontend
  - `crates/xpm-core` — package manager engine
  - `crates/xpm-makepkg` — source-build/chroot orchestration
  - `crates/xpm-progress` — terminal progress rendering
- Business logic goes in `xpm-core`; the binary crate handles CLI and
  orchestration.

## Code Style

- **Line width:** 100 characters max (see `rustfmt.toml`)
- **Clippy:** All warnings denied — run `cargo clippy -- -D warnings`
- **Error handling:** `thiserror` in the library, `anyhow` in the binary
- **Logging:** Use `tracing` macros, never `println!` for debug output
- **Tests:** Place tests in `#[cfg(test)] mod tests` within each file

## What to Contribute

- Bug fixes and error handling improvements
- New features from the roadmap
- Documentation improvements
- Test coverage for edge cases
- Performance optimizations
- Package format compatibility improvements

Check the [ROADMAP.md](ROADMAP.md) for planned features.

## Reporting Bugs

Open an issue on GitHub with:
- Steps to reproduce
- Expected vs actual behavior
- xpm version (`xpm --version`)
- Operating system and architecture

## Code of Conduct

Be respectful and constructive. We are building tools for the community.

## Recognition

Contributors are acknowledged in [ACKNOWLEDGMENTS.md](ACKNOWLEDGMENTS.md).
The list stores only the contributor's preferred name or handle and a link to
their profile; contribution descriptions are intentionally omitted to keep it
maintainable.

After a contribution is merged, the maintainer adds the contributor to that
file.

## License

By contributing, you agree that your contributions will be licensed under
GPL-3.0-or-later.
