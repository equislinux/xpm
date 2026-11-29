# xpm Documentation

Entry point for the xpm documentation. The project version is `0.1.1`; the
canonical command reference is [`CLI.md`](CLI.md).

## Start here

| Document | Language | Purpose |
|----------|----------|---------|
| [`CLI.md`](CLI.md) | English | Complete command, flag, environment and exit-code reference |
| [`en/usage.md`](en/usage.md) | English | Practical command guide and configuration examples |
| [`es/usage.md`](es/usage.md) | Español | Guía práctica de comandos y configuración |
| [`en/architecture.md`](en/architecture.md) | English | Internal design, modules, transactions and data layout |
| [`es/architecture.md`](es/architecture.md) | Español | Diseño interno, módulos, transacciones y datos |
| [`en/overview-and-status.md`](en/overview-and-status.md) | English | Project scope, current status and known issues |
| [`es/overview-and-status.md`](es/overview-and-status.md) | Español | Alcance, estado actual y problemas conocidos |
| [`en/module-map.md`](en/module-map.md) | English | Source tree index and "where do I find…?" |
| [`../README.md`](../README.md) | English | Project landing page, install and quick start |

## Operations

| Document | Purpose |
|----------|---------|
| [`FETCH_TARGETS.md`](FETCH_TARGETS.md) | Repository layout, mirror URLs and network behavior |
| [`INSTALL_AND_UPGRADE.md`](INSTALL_AND_UPGRADE.md) | Install/upgrade quick guide |
| [`SIGNING.md`](SIGNING.md) | Signed repository bootstrap, keyring and signature troubleshooting |
| [`GENERATIONS.md`](GENERATIONS.md) | Generations, snapshots and boot integration |
| [`RESOLVER.md`](RESOLVER.md) | Dependency resolver and provider model |
| [`INTEGRATION.md`](INTEGRATION.md) | Relationship with xpkg, x-repo and the X distro |
| [`INDEPENDENCE.md`](INDEPENDENCE.md) | Independence from pacman/libalpm |
| [`XFETCH_FULL_FLOW.md`](XFETCH_FULL_FLOW.md) | End-to-end package fetch example |

## Conventions

- `docs/CLI.md` is the canonical reference for commands and flags.
- `docs/en/` and `docs/es/` are paired guides; update both when behavior
  changes.
- Component documents (`FETCH_TARGETS`, `GENERATIONS`, `RESOLVER`, etc.) are
  implementation references and may be English-only.
- Configuration examples must match `etc/xpm.conf.example` and the defaults in
  `crates/xpm-core/src/config/types.rs`.
- Version, test counts and command descriptions should be checked against the
  current source before release.
