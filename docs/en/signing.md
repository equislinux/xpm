# Signed Repository Bootstrap and Keyring

This guide covers the signed `[x]`/native `.xp` repository, keyring setup and
signature troubleshooting. The canonical command reference is
[`CLI.md`](cli.md); configuration details are in
[`usage.md`](usage.md).

xpm verifies detached OpenPGP signatures through the system `gpg` binary and
the configured keyring/keyboxd. `sig_level` and `database_sig_level` control
`required` / `optional` / `never` enforcement, globally and per repository.
Successful package verifications are cached in `<artifact>.sig.verified` and
reused while the package, signature and trust store are unchanged.

## Keyring resolution

The keyring directory resolves at runtime:
1. the configured `gpg_dir`, when it exists;
2. the native `/etc/xpm/gnupg`;
3. the configured value again (useful for the error message).

Pacman's keyring is used only when configured explicitly, for compatibility.

## Signed repository bootstrap

Install the published trusted keyring and switch the repository to `required`:

```bash
# System-wide keyring directory (must match gpg_dir in /etc/xpm.conf)
sudo install -d -m 755 /etc/xpm/gnupg

# Repository public keyring
sudo curl -fsSL \
    https://equislinux.github.io/x-repo/x/x86_64/trustedkeys.gpg \
    -o /etc/xpm/gnupg/trustedkeys.gpg

# Optional: keep the ASCII-armored public key for auditing
sudo curl -fsSL \
    https://equislinux.github.io/x-repo/x/x86_64/signing.pub \
    -o /etc/xpm/gnupg/signing.pub
```

Then set the global policy:

```toml
[options]
gpg_dir = "/etc/xpm/gnupg/"
sig_level = "required"
```

Or override one repository:

```toml
[[repo]]
name = "x"
server = ["https://equislinux.github.io/x-repo/x/$arch"]
sig_level = "required"
```

## Key bootstrap checklist

Use this when consuming the X native `.xp` repository:

```bash
# 1) Keyring directory
sudo install -d -m 755 /etc/xpm/gnupg

# 2) Published keyring + public key
sudo curl -fsSL https://equislinux.github.io/x-repo/x/x86_64/trustedkeys.gpg \
    -o /etc/xpm/gnupg/trustedkeys.gpg
sudo curl -fsSL https://equislinux.github.io/x-repo/x/x86_64/signing.pub \
    -o /etc/xpm/gnupg/signing.pub

# 3) /etc/xpm.conf: x endpoint and required signatures
sudo tee /etc/xpm.conf >/dev/null <<'EOF'
[options]
root_dir = "/"
db_path = "/var/lib/xpm/"
cache_dir = "/var/cache/xpm/pkg/"
gpg_dir = "/etc/xpm/gnupg/"
sig_level = "required"
parallel_downloads = 10

[[repo]]
name = "x"
server = ["https://equislinux.github.io/x-repo/x/$arch"]
sig_level = "required"
EOF

# 4) Sync and install from the signed .xp repository
sudo xpm sync
sudo xpm install xpkg
```

## Signature troubleshooting

`signature required but could not be downloaded`
: Check that the package and database have a matching `.sig` in the
  `x/<arch>` endpoint.

`failed to load keyring` or `no certificates found in keyring`
: Confirm `gpg_dir` and the `trustedkeys.gpg` path in `/etc/xpm.conf`.

`signature is valid but key is unknown`
: Refresh `/etc/xpm/gnupg/trustedkeys.gpg` from the published endpoint and
  re-sync.

`Package not found`
: Confirm the repository URL is
  `https://equislinux.github.io/x-repo/x/$arch`, not the pacman endpoint under
  `/repo/<arch>`.

## See also

- [`CLI.md`](cli.md)
- [`usage.md`](usage.md) / [`usage.md`](../es/usage.md)
- [`signing.md`](../es/signing.md) (Spanish version)
- [`architecture.md`](architecture.md) (signature and keyring design)
- [`fetch-targets.md`](fetch-targets.md)
