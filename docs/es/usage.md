# xpm — Uso

Referencia de uso completa del binario `xpm`, basada en `crates/xpm/src/cli/`,
`crates/xpm/src/commands/` y el README del proyecto. Referencia de comandos:
[`cli.md`](cli.md).

---

## Flags globales

Estas flags las acepta cualquier subcomando.

| Flag | Corta | Valor | Descripción |
|------|-------|-------|-------------|
| `--config` | `-c` | `PATH` | Ruta del archivo de configuración (por defecto `/etc/xpm.conf`) |
| `--verbose` | `-v` | contador | Aumenta la verbosidad (`-v`, `-vv`, `-vvv`) |
| `--no-confirm` | | | Omite los prompts de confirmación (alias `--noconfirm`) |
| `--root` | `-r` | `PATH` | Directorio raíz de instalación alternativo |
| `--sysroot` | | `PATH` | Opera sobre un sistema invitado montado |
| `--dbpath` | `-b` | `PATH` | Directorio de base de datos alternativo |
| `--cachedir` | | `PATH` | Directorio de caché alternativo |
| `--no-color` | | | Desactiva la salida con color |
| `--no-alpm-hooks` | | | Omite los `.hook` estilo ALPM en esta transacción |
| `--shell-integration` | | | Activa shims en `~/.local/bin` para roots no-root |
| `--no-shell-integration` | | | Desactiva la integración de shell (por defecto) |
| `--scriptlets` | | `MODE` | `auto`, `skip` o `require` |
| `--noscriptlet` | | | Alias de `--scriptlets skip` |
| `--noprogressbar` | | | Desactiva el progreso (flag de compatibilidad) |

La CLI está definida con `clap` y exige un subcomando (`arg_required_else_help = true`).

## Comandos

### `sync` — Sincronizar bases de datos de paquetes

Alias: `Sy`. Descarga los archivos de base de datos `.db` (y `.files` best-effort) más recientes
de cada repositorio configurado y los parsea en bases de datos de sync locales.

```bash
xpm sync [OPTIONS]
xpm Sy [OPTIONS]
```

| Flag | Corta | Descripción |
|------|-------|-------------|
| `--force` | `-f` | Fuerza un refresh completo aunque las bases de datos parezcan al día |

Nota de implementación: `cmd_sync` en `commands/sync.rs` lanza workers de sync por repositorio en chunks
paralelos, prueba cada mirror configurado con reintentos, informa qué mirror respondió y luego
parsea los `.db` / `.files` descargados para poder mostrar el recuento local de paquetes. Los
fallos de sync remoto se recogen por repositorio; se intentan todos y el comando sale con error
si alguno falló.

El sync HTTP envía `ETag`/`If-Modified-Since`. Un `304` solo se acepta si el
`.db`/`.files` local coincide con el SHA-256 guardado al verificarlo, y los validadores quedan
asociados al mirror que los emitió. `.db` y `.files` se descargan en paralelo. Un `.db` nuevo
marca `.files` como stale; `upgrade` omite `.files` en su sync interno y `file-db` lo refresca
automáticamente. `--force` ignora los validadores.

### `install` — Instalar paquetes

Alias: `S`. Instala uno o más paquetes por nombre desde las bases de datos sincronizadas, o
directamente desde un archivo local `.xp` / `.pkg.tar.*`.

```bash
xpm install <PACKAGES>... [OPTIONS]
xpm install /ruta/al/paquete.pkg.tar.zst
xpm S <PACKAGES>... [OPTIONS]
```

| Flag | Corta | Descripción |
|------|-------|-------------|
| `--download-only` | `-w` | Solo descarga los paquetes, sin instalarlos |
| `--as-deps` | | Marca el paquete como instalado como dependencia |
| `--as-explicit` | | Marca el paquete como instalado explícitamente |
| `--needed` | | Omite paquetes ya instalados en la misma versión |
| `--no-optional` | | Flag de compatibilidad; las dependencias opcionales no se instalan automáticamente |
| `--print` | `-p` | Imprime el plan resuelto sin descargar ni instalar |
| `--overwrite` | | Permite archivos en conflicto que casen con PATTERN |
| `--assume-installed` | | Asume `PKG=VER` instalado durante la resolución |
| `--ignoregroup` | | Aceptado por compatibilidad; solo lo aplica `xpm upgrade` |

Comportamiento (de `commands/install/`): se cargan todas las bases sincronizadas configuradas y los
requisitos pedidos (`nombre` o `nombre=versión`) se resuelven con el solver SAT, que elige
candidatos, respeta `depends`/`conflicts` y los `provides` sin versión, y devuelve el cierre en
orden de dependencias. Cada paquete se descarga al directorio de caché, se comprueba contra un
`.sig` remoto según el `sig_level` efectivo y contra el `sha256sum` cuando la entrada lo incluye,
y luego se commitea como operaciones de instalación sobre un `Transaction` (los pedidos quedan
explícitos; las dependencias arrastradas, como deps; `--as-deps`/`--as-explicit` lo sobrescriben).
Con `--download-only` la ejecución se detiene tras descargar. En caso contrario xpm pide
confirmación (salvo `--no-confirm`) y la transacción extrae los archivos y registra cada paquete
en la base de datos local.

### `remove` — Eliminar paquetes

Alias: `R`. Elimina paquetes instalados usando el manifest de archivos registrado en la base de
datos local.

```bash
xpm remove <PACKAGES>... [OPTIONS]
xpm R <PACKAGES>... [OPTIONS]
```

| Flag | Corta | Descripción |
|------|-------|-------------|
| `--recursive` | `-s` | Elimina también las dependencias no necesarias |
| `--no-deps` | `-d` | Omite las comprobaciones de dependencias |
| `--cascade` | | Elimina paquetes que dependen de los objetivos |
| `--unneeded` | `-u` | Conserva objetivos aún requeridos por otro paquete |
| `--nosave` | `-n` | Elimina también los archivos de configuración (purga) |

El paquete debe estar registrado en la base de datos local (si no, xpm informa de que no está
instalado). Se pide confirmación salvo `--no-confirm`.

### `upgrade` — Actualización del sistema

Alias: `Su`. Actualiza todos los paquetes instalados a las versiones más recientes disponibles.

```bash
xpm upgrade [OPTIONS]
xpm Su [OPTIONS]
```

| Flag | Corta | Descripción |
|------|-------|-------------|
| `--force` | | Fuerza la reinstalación de paquetes ya al día |
| `--ignore` | | Omite paquetes concretos (repetible, `--ignore <PKG>`) |
| `--print` | `-p` | Imprime el plan sin descargar ni instalar |
| `--download-only` | `-w` | Descarga sin confirmar la actualización |
| `--overwrite` | | Permite archivos en conflicto que casen con PATTERN |
| `--ignoregroup` | | Omite actualizaciones de paquetes del GROUP |
| `--assume-installed` | | Asume `PKG=VER` instalado durante la resolución |

`upgrade` refresca siempre primero las bases de datos (equivalente a `pacman -Syu`) y luego
resuelve el cierre transitivo de los paquetes con versión más nueva, de modo que las dependencias
nuevas o que ahora se requieren se instalan en la misma pasada. Los paquetes actualizados
conservan su razón de instalación; las dependencias arrastradas se registran como deps. Sin
paquetes instalados informa de que no hay nada que hacer.

Con `parallel_upgrade_extract = true`, los upgrades seguros (sin scriptlet `.INSTALL` ni
backups de configuración) se extraen en paralelo; el resto sigue secuencial.

### `check` — Verificar o reparar archivos instalados

Alias: `Qk`. El modo rápido comprueba que cada ruta del manifiesto `files`
existe con el tipo correcto. `--full` verifica además hashes SHA-256 del
`.MTREE`, modos y enlaces simbólicos. `--repair` reconstruye el manifiesto
`files` desde el `.MTREE` guardado sin tocar los archivos instalados.

```bash
xpm check [--full] [PACKAGE...]
xpm check --repair [PACKAGE...]
xpm Qk [--full] [PACKAGE...]
```

| Flag | Descripción |
|------|-------------|
| `--full` | Verifica hashes, modos y enlaces |
| `--repair` | Reconstruye `files` desde `.MTREE` (incompatible con `--full`) |

`--repair` es la vía de recuperación cuando el manifiesto local de propiedad
está corrupto o desincronizado.

### `build` — Construir paquetes desde fuentes

Construye un `PKGBUILD` con `xpm-makepkg` y recoge los artefactos. `DIR` es
`.` por defecto; `--pkgdest` es `<DIR>/.xpm-packages` por defecto.

```bash
xpm build [DIR] [OPTIONS] [-- MAKEPKG_ARGS...]
```

Flags habituales: `--chroot`, `--chroot-dir PATH`, `--chroot-install PKG`,
`--preinstall PKG`, `--nodeps`, `--chroot-refresh`, `--chroot-ttl DAYS`,
`--nocheck`, `--clean`, `--install`, `--as-deps`, `--as-explicit`,
`--json PATH`, `--pkgdest`, `--srcdest`, `--builddir`. Lo que va tras `--`
se pasa a makepkg. La tabla completa está en [`cli.md`](cli.md).

### `bootstrap` — Preparar un root vacío

Prepara el root destino e instala el sistema base con xpm, sin pacman ni
pacstrap. Los paquetes son `base-devel` por defecto; el root sale de `--root` o
`root_dir`.

```bash
xpm --root /mnt bootstrap [PACKAGES]...
```

### `import-pacman` — Adoptar la base local de pacman

Importación de una sola dirección de los paquetes instalados desde pacman a la
base local de xpm. La base de pacman no se modifica.

```bash
xpm import-pacman [--from PATH] [--force]
```

| Flag | Descripción |
|------|-------------|
| `--from` | Directorio local de pacman (por defecto `/var/lib/pacman/local`) |
| `--force` | Sobrescribe entradas ya existentes |

### `query` — Consultar la base de datos local

Alias: `Q`. Lista los paquetes instalados desde la base de datos local.

```bash
xpm query [FILTER] [OPTIONS]
xpm Q [FILTER] [OPTIONS]
```

| Argumento / Flag | Corta | Descripción |
|------------------|-------|-------------|
| `FILTER` | | Filtro opcional por nombre de paquete |
| `--format` | | `plain` (por defecto) o `tsv` |
| `--explicit` | `-e` | Solo paquetes instalados explícitamente |
| `--deps` | `-d` | Solo paquetes instalados como dependencias |
| `--search` | | Trata `FILTER` como subcadena |
| `--quiet` | `-q` | Imprime solo nombres de paquete |
| `--owner` | | Paquete instalado propietario de una ruta |
| `--foreign` | `-m` | Paquetes ausentes de todas las bases sync |
| `--native` | `-n` | Paquetes presentes en alguna base sync |
| `--file` | | Consulta un archivo de paquete en vez de la base local |
| `--changelog` | | Muestra el changelog guardado |
| `--unrequired` | | Paquetes que ningún otro paquete instalado requiere |
| `--orphans` | `-t` | Paquetes huérfanos (ya no requeridos) |
| `--upgrades` | `-u` | Paquetes con actualizaciones disponibles |

Nota de implementación: implementado contra las bases local y sync (filtro por nombre más
`--explicit`, `--deps` y `--upgrades`). `--orphans` lista paquetes de dependencia que ningún
paquete explícito requiere, usando las aristas `depends`/`provides` registradas al instalar;
las entradas legacy sin registro se omiten.

### `search` — Buscar paquetes

Alias: `Ss`. Busca paquetes por nombre, descripción o provides.

```bash
xpm search <QUERY> [OPTIONS]
xpm Ss <QUERY> [OPTIONS]
```

| Flag | Corta | Descripción |
|------|-------|-------------|
| `--local` | `-l` | Busca en la base de datos local en lugar de en las de sync |

Nota de implementación: implementado como match case-insensitive sobre nombre, descripción y
provides; `--local` matchea nombres de paquetes instalados.

### `info` — Información de paquete

Alias: `Si`. Muestra información detallada de un paquete.

```bash
xpm info <PACKAGE> [OPTIONS]
xpm Si <PACKAGE> [OPTIONS]
```

| Flag | Corta | Descripción |
|------|-------|-------------|
| `--local` | `-l` | Consulta la base de datos local en lugar de las de sync |

Nota de implementación: implementado; combina la entrada instalada con la entrada sync de mayor
prioridad, y `--local` limita la salida a la base instalada.

### `files` — Listar archivos de un paquete

Alias: `Ql`. Lista todos los archivos que pertenecen a un paquete instalado.

```bash
xpm files <PACKAGE>
xpm Ql <PACKAGE>
```

Nota de implementación: implementado; lee el manifiesto `files` registrado al instalar (vacío
para instalaciones legacy).

### `mark` — Cambiar la razón de instalación

```bash
xpm mark --as-deps <PACKAGES>...
xpm mark --as-explicit <PACKAGES>...
```

Cambia la razón registrada sin reinstalar. Alias: `D`.

### `deptest` — Probar especificaciones de dependencias

```bash
xpm deptest <DEPENDENCIES>...
xpm T <DEPENDENCIES>...
```

Comprueba si especificaciones como `glibc>=2.39` o `libfoo.so=1-64` están
satisfechas por paquetes instalados.

### `groups` — Listar grupos de paquetes

```bash
xpm groups [GROUP] [--local] [--quiet] [--names]
```

Sin grupo, lista miembros por defecto o nombres de grupo con `--names`.
`--local` usa la base local; `--quiet` imprime solo nombres de paquete.

### `list` — Listar paquetes disponibles

```bash
xpm list [REPO] [--quiet]
```

Lista paquetes de sync, opcionalmente restringido a un repositorio.

### `clean` — Eliminar paquetes de la caché

```bash
xpm clean [--all]
```

Sin `--all`, elimina paquetes cacheados cuya versión no esté instalada. `--all`
elimina toda la caché, incluidas las versiones instaladas. Los flags `-Sc`/`-Scc`
mapean a limpieza segura/total en modo compatibilidad pacman.

### `file-db` — Consultar las bases de archivos de sync

```bash
xpm -F [OPTIONS] <PATH>...
xpm -Fl <PACKAGE>...
```

| Flag | Corta | Descripción |
|------|-------|-------------|
| `--refresh` | `-y` | Refresca bases primero (`-yy` fuerza) |
| `--list` | `-l` | Trata los objetivos como paquetes y lista sus archivos |
| `--quiet` | `-q` | Imprime solo `repo/paquete` |
| `--repo` | | Restringe a un repositorio |

La base local `.files` se refresca automáticamente cuando un upgrade la marca
como stale.

### `history`, `rollback`, `diff` — Journal y generaciones

- `xpm history [--json]` — transacciones registradas, la más nueva primero. Las terminadas
  enlazan la generación que produjeron (`gen:NNNN`, si el directorio de estado es legible).
- `xpm rollback [--last | --journal <ID>] [--dry-run]` — reaplica la inversa de una transacción
  exitosa usando la caché de paquetes; aborta antes de tocar nada si falta un paquete viejo.
- `xpm diff <GENERATION> [--json]` — compara los paquetes instalados contra el `packages.tsv`
  de una generación (`current` resuelve el id por defecto).

Los archivos de configuración declarados con `backup` en `.PKGINFO` siguen la semántica de
pacman: `.pacnew` al instalar/actualizar y `.pacsave` al eliminar (se desactiva con `--nosave`).
Los hooks estilo pacman de `/usr/share/libalpm/hooks` y `/etc/pacman.d/hooks` corren alrededor de
cada transacción.

### `repo` — Gestión de repositorios

Gestiona los repositorios añadidos por el usuario (temporales). Los predefinidos vienen de
`/etc/xpm.conf`; los añadidos por el usuario se guardan como archivos TOML bajo `/etc/xpm.d/`.

```bash
xpm repo list                 # repositorios predefinidos + añadidos por el usuario
xpm repo add <NAME> <URL>     # añade un repositorio temporal
xpm repo remove <NAME>        # elimina un repositorio añadido por el usuario
```

Ejemplos (del help integrado):

```bash
xpm repo add chaotic-aur https://cdn-mirror.chaotic.cx/$repo/$arch
xpm repo add my-repo https://username.github.io/my-repo/$arch
xpm repo add local file:///srv/packages/$arch
```

`repo add` se niega a sobrescribir una entrada existente del mismo nombre. Tras añadir un
repositorio, ejecuta `xpm sync` para traer su base de datos.

### Archivo de configuración y mirrors

Los repositorios predefinidos se definen en `/etc/xpm.conf` (TOML). Cada bloque `[[repo]]` es
un repositorio lógico, y su clave `server` es una lista ordenada de mirrors para ese mismo
repositorio:

```toml
[[repo]]
name = "core"
server = [
    "https://mirror.rackspace.com/archlinux/$repo/os/$arch",
    "https://geo.mirror.pkgbuild.com/$repo/os/$arch",
    "https://mirror.osbeck.com/archlinux/$repo/os/$arch",
]
sig_level = "required"
database_sig_level = "optional"
```

`$repo` y `$arch` se expanden al descargar. xpm prueba los mirrors en el orden indicado y usa el
primero que sirve la base de datos; las descargas de paquetes usan la misma lista. El orden es
de preferencia y failover, no una medición de latencia, así que pon primero el mirror más
confiable para tu red.

Reglas a tener en cuenta:

- Declara cada repositorio una sola vez. Dos bloques `[[repo]]` con el mismo `name` escriben el
  mismo archivo `<name>.db` y entran en conflicto; para agregar mirrors, amplía la lista
  `server` existente.
- `xpm repo add <NAME> <URL>` agrega un repositorio distinto (se guarda en
  `/etc/xpm.d/<name>.toml`), no agrega un mirror a uno existente, y se niega a sobrescribir un
  nombre ya presente.
- El orden de los repositorios es prioridad de paquetes: gana el primero que provee el paquete.
  Los repositorios testing y unstable deben ir antes que sus equivalentes estables para tener
  efecto; los staging son para trabajo de empaquetado.
- `/etc/xpm.conf` es un archivo de configuración plano y no pertenece a ningún paquete. Los
  cambios sobreviven reinicios y actualizaciones de paquetes. Reinstalar X regenera el archivo
  con el valor por defecto del instalador (`X_XPM_ARCH_MIRROR`, que usa
  `geo.mirror.pkgbuild.com`).
- Después de editar el archivo, ejecuta `sudo xpm sync --force`. `xpm clean` solo elimina
  paquetes cacheados; no reinicia las bases de datos de sync. Si un sync falla y queda una base
  vieja, los paquetes de esa base pueden devolver 404 hasta el próximo sync exitoso.

Cobertura de mirrors para los repositorios oficiales de Arch:

| Mirror | Repositorios | Notas |
|--------|--------------|-------|
| `https://mirror.rackspace.com/archlinux/$repo/os/$arch` | los 14 | Incluye `*-debug` |
| `https://geo.mirror.pkgbuild.com/$repo/os/$arch` | los 14 | GeoDNS oficial; la velocidad varía |
| `https://mirror.osbeck.com/archlinux/$repo/os/$arch` | todos menos `*-debug` | Debug devuelve 404 |

#### Copiar y pegar: X más todos los repositorios oficiales de Arch

El siguiente archivo es un `/etc/xpm.conf` completo. Mantiene primero el repositorio firmado
`[x]` y agrega todos los repositorios oficiales de Arch: estables, testing, staging, debug y
unstable. Los repositorios testing, staging y unstable cambian rápido, así que habilita solo
los bloques que necesites. El ejemplo sigue el layout de repositorios de x86_64; otras
arquitecturas usan los repositorios publicados para esa arquitectura.

```toml
[options]
root_dir = "/"
db_path = "/var/lib/xpm"
cache_dir = "/var/cache/xpm/pkg"
log_file = "/var/log/xpm.log"
gpg_dir = "/etc/xpm/gnupg"
sig_level = "required"
database_sig_level = "optional"
parallel_downloads = 10
# parallel_upgrade_extract = true   # extracción paralela opt-in de upgrades seguros
# scriptlet_mode = "auto"           # auto | skip | require
# shell_integration = false

[[repo]]
name = "x"
server = ["https://equislinux.github.io/x-repo/x/$arch"]
sig_level = "required"
database_sig_level = "required"

# Los repositorios testing y unstable deben ir antes que sus equivalentes
# estables para tener efecto: gana el primero que provee el paquete.
[[repo]]
name = "core-testing"
server = [
    "https://mirror.rackspace.com/archlinux/$repo/os/$arch",
    "https://geo.mirror.pkgbuild.com/$repo/os/$arch",
]
sig_level = "required"
database_sig_level = "optional"

[[repo]]
name = "extra-testing"
server = [
    "https://mirror.rackspace.com/archlinux/$repo/os/$arch",
    "https://geo.mirror.pkgbuild.com/$repo/os/$arch",
]
sig_level = "required"
database_sig_level = "optional"

[[repo]]
name = "multilib-testing"
server = [
    "https://mirror.rackspace.com/archlinux/$repo/os/$arch",
    "https://geo.mirror.pkgbuild.com/$repo/os/$arch",
]
sig_level = "required"
database_sig_level = "optional"

[[repo]]
name = "kde-unstable"
server = [
    "https://mirror.rackspace.com/archlinux/$repo/os/$arch",
    "https://geo.mirror.pkgbuild.com/$repo/os/$arch",
]
sig_level = "required"
database_sig_level = "optional"

[[repo]]
name = "gnome-unstable"
server = [
    "https://mirror.rackspace.com/archlinux/$repo/os/$arch",
    "https://geo.mirror.pkgbuild.com/$repo/os/$arch",
]
sig_level = "required"
database_sig_level = "optional"

[[repo]]
name = "core"
server = [
    "https://mirror.rackspace.com/archlinux/$repo/os/$arch",
    "https://geo.mirror.pkgbuild.com/$repo/os/$arch",
]
sig_level = "required"
database_sig_level = "optional"

[[repo]]
name = "extra"
server = [
    "https://mirror.rackspace.com/archlinux/$repo/os/$arch",
    "https://geo.mirror.pkgbuild.com/$repo/os/$arch",
]
sig_level = "required"
database_sig_level = "optional"

[[repo]]
name = "multilib"
server = [
    "https://mirror.rackspace.com/archlinux/$repo/os/$arch",
    "https://geo.mirror.pkgbuild.com/$repo/os/$arch",
]
sig_level = "required"
database_sig_level = "optional"

# Los repositorios staging se colocan después de los estables a propósito. Son
# para trabajo de empaquetado; muévelos antes de los estables solo si estás
# preparando paquetes.
[[repo]]
name = "core-staging"
server = [
    "https://mirror.rackspace.com/archlinux/$repo/os/$arch",
    "https://geo.mirror.pkgbuild.com/$repo/os/$arch",
]
sig_level = "required"
database_sig_level = "optional"

[[repo]]
name = "extra-staging"
server = [
    "https://mirror.rackspace.com/archlinux/$repo/os/$arch",
    "https://geo.mirror.pkgbuild.com/$repo/os/$arch",
]
sig_level = "required"
database_sig_level = "optional"

[[repo]]
name = "multilib-staging"
server = [
    "https://mirror.rackspace.com/archlinux/$repo/os/$arch",
    "https://geo.mirror.pkgbuild.com/$repo/os/$arch",
]
sig_level = "required"
database_sig_level = "optional"

# Los repositorios debug contienen paquetes con el sufijo -debug; su orden
# respecto de los demás no importa.
[[repo]]
name = "core-debug"
server = [
    "https://mirror.rackspace.com/archlinux/$repo/os/$arch",
    "https://geo.mirror.pkgbuild.com/$repo/os/$arch",
]
sig_level = "required"
database_sig_level = "optional"

[[repo]]
name = "extra-debug"
server = [
    "https://mirror.rackspace.com/archlinux/$repo/os/$arch",
    "https://geo.mirror.pkgbuild.com/$repo/os/$arch",
]
sig_level = "required"
database_sig_level = "optional"

[[repo]]
name = "multilib-debug"
server = [
    "https://mirror.rackspace.com/archlinux/$repo/os/$arch",
    "https://geo.mirror.pkgbuild.com/$repo/os/$arch",
]
sig_level = "required"
database_sig_level = "optional"
```

#### Variante: preferir osbeck (no disponible para `*-debug`)

`mirror.osbeck.com` es rápido desde muchas redes pero no replica los repositorios debug. Para
preferirlo, ponlo primero en todos los bloques excepto `core-debug`, `extra-debug` y
`multilib-debug`:

```toml
[[repo]]
name = "core"
server = [
    "https://mirror.osbeck.com/archlinux/$repo/os/$arch",
    "https://mirror.rackspace.com/archlinux/$repo/os/$arch",
    "https://geo.mirror.pkgbuild.com/$repo/os/$arch",
]
sig_level = "required"
database_sig_level = "optional"

[[repo]]
name = "core-debug"
server = [
    "https://mirror.rackspace.com/archlinux/$repo/os/$arch",
    "https://geo.mirror.pkgbuild.com/$repo/os/$arch",
]
sig_level = "required"
database_sig_level = "optional"
```

Repite el mismo patrón para el resto de los repositorios.

### `usage` — Ayuda integrada

Muestra ayuda de uso detallada para toda la herramienta o para un tema/comando.

```bash
xpm usage                    # visión general
xpm usage commands           # lista todos los comandos
xpm usage config             # formato del archivo de configuración
xpm usage repos              # gestión de repositorios
xpm usage <command>          # ayuda de un comando concreto (sync, install, remove, upgrade, ...)
```

`xpm <command> --help` y `xpm help <command>` también funcionan vía clap.

## Barras de progreso

El progreso se divide por fase: las descargas usan `x`; verificación,
instalación, actualización y eliminación usan `/`. La línea combinada
`:: [bar] download | verify | extract` ya no existe.

## Aliases estilo pacman

| Alias | Se asigna a | Equivalente en pacman |
|-------|-------------|-----------------------|
| `Sy` | `sync` | `pacman -Sy` |
| `S` | `install` | `pacman -S` |
| `R` | `remove` | `pacman -R` |
| `Su` | `upgrade` | `pacman -Su` |
| `Q` | `query` | `pacman -Q` |
| `Ss` | `search` | `pacman -Ss` |
| `Si` | `info` | `pacman -Si` |
| `Ql` | `files` | `pacman -Ql` |
| `Qk` | `check` | `pacman -Qk` |
| `D` | `mark` | `pacman -D` |
| `T` | `deptest` | `pacman -T` |
| `-F` | `file-db` | `pacman -F` |
| `-Sl` | `list` | `pacman -Sl` |
| `-Sg` | `groups` | `pacman -Sg` |
| `-Sc` / `-Scc` | `clean` / `clean --all` | `pacman -Sc` / `-Scc` |

Los aliases sin guion (`Sy`, `S`, `R`, ...) son subcomandos; las entradas con guion (`-F`, `-Sl`, `-Sc`) son flags estilo pacman gestionados por la capa de compatibilidad.

## Flujo de trabajo típico

```bash
xpm sync                       # refresca las bases de datos de paquetes
xpm install <package>          # instala un paquete
xpm upgrade                    # actualiza los paquetes instalados (hace sync primero)
xpm query                      # lista los paquetes instalados
xpm remove <package>           # elimina un paquete
```

El uso no interactivo (scripts) necesita `--no-confirm`. Para experimentos aislados/sin root usa
`--config`, `--root`, `--dbpath` y `--cachedir` apuntando a directorios temporales; cuando la
raíz de instalación no es `/`, xpm activa la integración de shell y crea shims de comandos en
`~/.local/bin` (con líneas de export de PATH en `~/.bashrc` y `~/.zshrc`).

## Variables de entorno y códigos de salida

`RUST_LOG` se respeta a través del `EnvFilter` de `tracing-subscriber` para controlar la
verbosidad de los logs. [`cli.md`](cli.md) documenta además `XPM_HOOKS_DIR`,
`XPM_ALPM_HOOKS_DIRS`, `XPM_PACMAN_SHIM`, `XPM_ALPM_HOOKS_NO_CHROOT`,
`XPM_EXTRACT_WORKERS`, `XPM_NO_PROGRESS` y `X_GEN_STATE`. `XPM_CONFIG`,
`XPM_CACHE_DIR` y `NO_COLOR` no los lee xpm; usa `--config`, `--cachedir` y `--no-color`.

Códigos de salida actuales: `0` éxito, `1` fallo de runtime (paquete no encontrado,
resolver/conflicto, firma, transacción, check, etc.) y `2` error de uso del CLI (clap).
Cualquier otro código debe tratarse como fallo.

## Referencias

- Índice de documentación: [`README.md`](README.md)
- Referencia CLI: [`cli.md`](cli.md)
- Objetivos de fetch y layout de mirrors: [`fetch-targets.md`](fetch-targets.md)
- Guía rápida de install/upgrade: [`install-and-upgrade.md`](install-and-upgrade.md)
- Repositorio firmado y keyring: [`signing.md`](signing.md)
- Configuración de ejemplo: [`../../etc/xpm.conf.example`](../../etc/xpm.conf.example)
- Definición de comandos: [`../../crates/xpm/src/cli/`](../../crates/xpm/src/cli/),
  despacho: [`../../crates/xpm/src/commands/mod.rs`](../../crates/xpm/src/commands/mod.rs)
