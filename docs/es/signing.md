# Repositorio firmado y keyring

Esta guía cubre el repositorio firmado `[x]`/nativo `.xp`, la configuración del
keyring y la resolución de problemas de firma. La referencia de
comandos es [`cli.md`](cli.md); los detalles de configuración están en
[`usage.md`](usage.md).

xpm verifica firmas OpenPGP separadas mediante el binario `gpg` del sistema y
el keyring/keyboxd configurado. `sig_level` y `database_sig_level` controlan el
enforcement `required` / `optional` / `never`, globalmente y por repositorio.
Las verificaciones de paquetes correctas se cachean en
`<artifact>.sig.verified` y se reutilizan mientras no cambien el paquete, la
firma y el trust store.

## Resolución del keyring

El directorio del keyring se resuelve en runtime:
1. el `gpg_dir` configurado, si existe;
2. el keyring nativo `/etc/xpm/gnupg`;
3. el valor configurado de nuevo (útil para el mensaje de error).

El keyring de pacman solo se usa cuando se configura explícitamente, por
compatibilidad.

## Bootstrap de repositorio firmado

Instala el keyring publicado y cambia el repositorio a `required`:

```bash
# Directorio de keyring del sistema (debe coincidir con gpg_dir en /etc/xpm.conf)
sudo install -d -m 755 /etc/xpm/gnupg

# Keyring público del repositorio
sudo curl -fsSL \
    https://equislinux.github.io/x-repo/x/x86_64/trustedkeys.gpg \
    -o /etc/xpm/gnupg/trustedkeys.gpg

# Opcional: conservar la clave pública ASCII para auditoría
sudo curl -fsSL \
    https://equislinux.github.io/x-repo/x/x86_64/signing.pub \
    -o /etc/xpm/gnupg/signing.pub
```

Después configura la política global:

```toml
[options]
gpg_dir = "/etc/xpm/gnupg/"
sig_level = "required"
```

O sobreescribe un repositorio concreto:

```toml
[[repo]]
name = "x"
server = ["https://equislinux.github.io/x-repo/x/$arch"]
sig_level = "required"
```

## Checklist de bootstrap de claves

Úsalo al consumir el repositorio nativo `.xp` de X:

```bash
# 1) Directorio de keyring
sudo install -d -m 755 /etc/xpm/gnupg

# 2) Keyring publicado + clave pública
sudo curl -fsSL https://equislinux.github.io/x-repo/x/x86_64/trustedkeys.gpg \
    -o /etc/xpm/gnupg/trustedkeys.gpg
sudo curl -fsSL https://equislinux.github.io/x-repo/x/x86_64/signing.pub \
    -o /etc/xpm/gnupg/signing.pub

# 3) /etc/xpm.conf: endpoint x y firmas requeridas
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

# 4) Sync e install desde el repositorio .xp firmado
sudo xpm sync
sudo xpm install xpkg
```

## Problemas de firma

`signature required but could not be downloaded`
: Comprueba que el paquete y la base de datos tengan su `.sig` en el endpoint
  `x/<arch>`.

`failed to load keyring` o `no certificates found in keyring`
: Confirma `gpg_dir` y la ruta `trustedkeys.gpg` en `/etc/xpm.conf`.

`signature is valid but key is unknown`
: Refresca `/etc/xpm/gnupg/trustedkeys.gpg` desde el endpoint publicado y
  vuelve a sincronizar.

`Package not found`
: Confirma que la URL del repositorio es
  `https://equislinux.github.io/x-repo/x/$arch`, no el endpoint pacman bajo
  `/repo/<arch>`.

## Ver también

- [`cli.md`](cli.md)
- [`usage.md`](usage.md) / [`usage.md`](../en/usage.md)
- [`architecture.md`](architecture.md) (diseño de firma y keyring)
- [`fetch-targets.md`](fetch-targets.md)
