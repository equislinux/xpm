# xpm Documentation (English)

Project version: `0.1.1`. The canonical command reference is [`cli.md`](cli.md).

## Core

- [Quick start](quick-start.md) — install, build from source, first commands and configuration.
- [CLI reference](cli.md) — all commands, flags, environment variables and exit codes.
- [Usage](usage.md) — practical command guide and configuration examples.
- [Architecture](architecture.md) — internal design, modules, transactions and data layout.
- [Overview and status](overview-and-status.md) — project scope, current status and known issues.
- [Future integration](future-integration.md) — pending work before xpm becomes the main install path.
- [Module map](module-map.md) — source tree index and "where do I find…?".

## Operations

- [Fetch targets](fetch-targets.md) — repository layout, mirror URLs and network behavior.
- [Install and upgrade](install-and-upgrade.md) — install/upgrade quick guide.
- [Kavrion kernel policy](kernel-policy.md) — opt-in policy data, `--force` and the active profile.
- [Kavrion integration](kavrion-integration.md) — opt-in `xpm kavrion` commands, module metadata/index and versioned `linux` diagnostics.
- [Signing and keyring](signing.md) — signed repository bootstrap and signature troubleshooting.
- [Generations](generations.md) — generations, snapshots and boot integration.
- [Resolver](resolver.md) — dependency resolver and provider model.
- [Integration](integration.md) — relationship with xpkg, x-repo and the X distro.
- [Independence](independence.md) — independence from pacman/libalpm.
- [End-to-end fetch example](xfetch-full-flow.md) — full install flow example.

## Repository documents

- [Project README](../../README.md)
- [Contributing](../../CONTRIBUTING.md)
- [Security policy](../../SECURITY.md)
- [Support](../../SUPPORT.md)
- [Code of conduct](../../CODE_OF_CONDUCT.md)
- [Contributors](../../ACKNOWLEDGMENTS.md)
- [Roadmap](../../ROADMAP.md)
- [License](../../LICENSE)

## Conventions

- `docs/en/cli.md` is the canonical command reference.
- Spanish guides live in [`../es/`](../es/README.md).
- Configuration examples must match `etc/xpm.conf.example` and the defaults in
  `crates/xpm-core/src/config/types.rs`.
