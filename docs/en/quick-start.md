# xpm — Quick Start

Install `xpm`, run the first commands and point it at the configuration file.
The full command reference is [`cli.md`](cli.md).

## Install the latest published build

```bash
curl -fsSL https://raw.githubusercontent.com/equislinux/xpm/main/install.sh | bash
```

`INSTALL_PREFIX` and `XPM_PKG_URL` override the install prefix and package URL;
see [`install.sh`](../../install.sh).

## Build from source

```bash
git clone https://github.com/equislinux/xpm.git
cd xpm
cargo build --release
sudo install -Dm755 target/release/xpm /usr/local/bin/xpm
```

## First commands

```bash
sudo xpm sync                 # refresh repository metadata
sudo xpm install <package>    # install a package and its dependencies
sudo xpm upgrade              # upgrade the system
sudo xpm check --repair       # rebuild a corrupted local files manifest
```

`xpm check --repair` rebuilds the `files` manifest from the stored `.MTREE`
without touching installed files. Use `xpm --help` for all commands and
`xpm <command> --help` for flags.

## Configuration

Configuration lives in `/etc/xpm.conf` (TOML). The full example is
[`etc/xpm.conf.example`](../../etc/xpm.conf.example); command and configuration
details are in the [CLI reference](cli.md) and [usage guide](usage.md).

## Security

Packages and databases support detached OpenPGP signatures through the system
`gpg` keyring. `sig_level` and `database_sig_level` control
`required`/`optional`/`never` enforcement. Keyring setup and troubleshooting:
[`signing.md`](signing.md).

## Next

- [Install and upgrade](install-and-upgrade.md) — standard install and upgrade workflow.
- [Signing and keyring](signing.md) — signed repositories, enforcement levels and signature troubleshooting.
- [Usage](usage.md) — full command guide and configuration examples.
- [CLI reference](cli.md) — canonical command reference.
