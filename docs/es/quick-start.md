# xpm — inicio rápido

Instala `xpm`, ejecuta los primeros comandos y apunta la configuración.
La referencia completa de comandos es [`cli.md`](cli.md).

## Instalar la última build publicada

```bash
curl -fsSL https://raw.githubusercontent.com/equislinux/xpm/main/install.sh | bash
```

`INSTALL_PREFIX` y `XPM_PKG_URL` sobrescriben el prefijo de instalación y la URL
del paquete; ver [`install.sh`](../../install.sh).

## Compilar desde el código fuente

```bash
git clone https://github.com/equislinux/xpm.git
cd xpm
cargo build --release
sudo install -Dm755 target/release/xpm /usr/local/bin/xpm
```

## Primeros comandos

```bash
sudo xpm sync                 # refrescar la metadata de repositorios
sudo xpm install <package>    # instalar un paquete y sus dependencias
sudo xpm upgrade              # actualizar el sistema
sudo xpm check --repair       # reconstruir un manifiesto local corrupto
```

`xpm check --repair` reconstruye el manifiesto `files` desde el `.MTREE`
almacenado sin tocar los archivos instalados. Usa `xpm --help` para todos los
comandos y `xpm <command> --help` para los flags.

## Configuración

La configuración vive en `/etc/xpm.conf` (TOML). El ejemplo completo está en
[`etc/xpm.conf.example`](../../etc/xpm.conf.example); los detalles de comandos y
configuración están en la [referencia CLI](cli.md) y la [guía de uso](usage.md).

## Seguridad

Los paquetes y las bases de datos admiten firmas detached OpenPGP mediante el
keyring del sistema `gpg`. `sig_level` y `database_sig_level` controlan el
enforcement `required`/`optional`/`never`. Configuración del keyring y
resolución de problemas: [`signing.md`](signing.md).

## Siguientes pasos

- [Instalar y actualizar](install-and-upgrade.md) — flujo estándar de instalación y upgrades.
- [Firmas y keyring](signing.md) — repositorios firmados, niveles de enforcement y resolución de problemas.
- [Uso](usage.md) — guía completa de comandos y configuración.
- [Referencia CLI](cli.md) — referencia canónica de comandos.
