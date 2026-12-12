<h1 align="center">X Package Manager</h1>
<p align="center">
    <img alt="License" src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg">
    <img alt="Rust" src="https://img.shields.io/badge/Rust-000000?logo=rust&logoColor=white">
    <img alt="Version" src="https://img.shields.io/badge/version-0.1.1-blue">
    <img alt="Tests" src="https://img.shields.io/badge/tests-local%20suite-2ea44f">
</p>

<p align="center">Native package manager for the X distribution, written in Rust.</p>

`xpm` manages Arch-style `.pkg.tar.zst` packages and ALPM repository databases,
and the native `.xp` format produced by [`xpkg`](https://github.com/equislinux/xpkg).
It resolves dependencies with `resolvo`, verifies detached OpenPGP signatures
through the system `gpg` keyring, and keeps its own local package database.

## Documentation

Start with the [documentation index](docs/README.md) or the [quick start](docs/en/quick-start.md) / [inicio rápido](docs/es/quick-start.md).

| Document | Contents |
|---|---|
| [Quick start](docs/en/quick-start.md) / [Inicio rápido](docs/es/quick-start.md) | Install script, build from source, first commands and configuration. |
| [CLI reference](docs/en/cli.md) / [Referencia CLI](docs/es/cli.md) | Commands, flags, environment variables and exit codes. |
| [Usage](docs/en/usage.md) / [Uso](docs/es/usage.md) | Practical command guide and configuration examples. |
| [Architecture](docs/en/architecture.md) / [Arquitectura](docs/es/architecture.md) | Internal design, modules, transactions and data layout. |
| [Overview and status](docs/en/overview-and-status.md) / [Resumen y estado](docs/es/overview-and-status.md) | Project scope, capabilities, current status and known issues. |
| [Module map](docs/en/module-map.md) / [Mapa de módulos](docs/es/module-map.md) | Source tree index and "where do I find…?". |
| [Kavrion integration](docs/en/kavrion-integration.md) / [Integración con Kavrion](docs/es/kavrion-integration.md) | Opt-in `xpm kavrion`, modules and versioned `linux` diagnostics. |
| [Kavrion kernel policy](docs/en/kernel-policy.md) / [Política de kernels Kavrion](docs/es/kernel-policy.md) | Opt-in policy data, `--force` and the active profile. |
| [Future integration](docs/en/future-integration.md) / [Integración futura](docs/es/future-integration.md) | Pending work before xpm becomes the main install path. |
| [Install and upgrade](docs/en/install-and-upgrade.md) / [Instalar y actualizar](docs/es/install-and-upgrade.md) | Standard install and upgrade workflow. |
| [Signing and keyring](docs/en/signing.md) / [Firmas y keyring](docs/es/signing.md) | Signed repositories, enforcement levels and signature troubleshooting. |
| [Fetch targets](docs/en/fetch-targets.md) / [Destinos de fetch](docs/es/fetch-targets.md) | Repository layout, mirror URLs and network behavior. |
| [Generations](docs/en/generations.md) / [Generaciones](docs/es/generations.md) | Generations, snapshots and boot integration. |
| [Resolver](docs/en/resolver.md) / [Resolver](docs/es/resolver.md) | Dependency resolver and provider model. |
| [Integration](docs/en/integration.md) / [Integración](docs/es/integration.md) | Relationship with xpkg, x-repo and the X distro. |
| [Independence](docs/en/independence.md) / [Independencia](docs/es/independence.md) | Independence from pacman and libalpm. |
| [End-to-end fetch example](docs/en/xfetch-full-flow.md) / [Ejemplo de fetch completo](docs/es/xfetch-full-flow.md) | Full install flow example. |

Kavrion integration is opt-in. A generic xpm does not load the kernel policy,
filter candidates, block `linux` or run Kavrion transaction actions. It is
enabled by installing the `kavrion-kernel-policy` package, creating
`/etc/kavrion/profile`, defining `XPM_KERNEL_POLICY`/`XPM_KAVRION_PROFILE`, or
forcing `XPM_KAVRION=1`; `XPM_KAVRION=0` disables it explicitly. Keeping the
integration opt-in is a requirement for upstream xpm.

Project documents: [Contributing](CONTRIBUTING.md), [Security policy](SECURITY.md),
[Support](SUPPORT.md), [Code of conduct](CODE_OF_CONDUCT.md),
[Roadmap](ROADMAP.md), [Wiki](https://github.com/equislinux/wiki).

## Status

Current version: `0.1.1`. Development roadmap: [ROADMAP.md](ROADMAP.md).

## License and contributors

GPL-3.0-or-later. See [LICENSE](LICENSE). Contributors are acknowledged in [ACKNOWLEDGMENTS.md](ACKNOWLEDGMENTS.md).
