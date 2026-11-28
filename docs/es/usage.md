# xpm — Uso

Referencia de uso completa del binario `xpm`, basada en `crates/xpm/src/cli.rs`,
`crates/xpm/src/main.rs` y el README del proyecto.

---

## Flags globales

Estas flags las acepta cualquier subcomando.

| Flag | Corta | Valor | Descripción |
|------|-------|-------|-------------|
| `--config` | `-c` | `PATH` | Ruta del archivo de configuración (por defecto `/etc/xpm.conf`) |
| `--verbose` | `-v` | contador | Aumenta la verbosidad (`-v`, `-vv`, `-vvv`) |
| `--no-confirm` | | | Omite los prompts de confirmación |
| `--root` | | `PATH` | Directorio raíz de instalación alternativo |
| `--dbpath` | | `PATH` | Directorio de base de datos alternativo |
| `--cachedir` | | `PATH` | Directorio de caché alternativo |
| `--no-color` | | | Desactiva la salida con color |
| `--no-alpm-hooks` | | | Omite los `.hook` estilo ALPM en esta transacción |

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

Nota de implementación: `cmd_sync` en `main.rs` lanza workers de sync por repositorio en chunks
paralelos, prueba cada mirror configurado con reintentos, informa qué mirror respondió y luego
parsea los `.db` / `.files` descargados para poder mostrar el recuento local de paquetes. Los
fallos de sync remoto se avisan sin abortar toda la ejecución.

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
| `--no-optional` | | Omite las dependencias opcionales |

Comportamiento (de `main.rs`): se cargan todas las bases sincronizadas configuradas y los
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

`upgrade` refresca siempre primero las bases de datos (equivalente a `pacman -Syu`) y luego
resuelve el cierre transitivo de los paquetes con versión más nueva, de modo que las dependencias
nuevas o que ahora se requieren se instalan en la misma pasada. Los paquetes actualizados
conservan su razón de instalación; las dependencias arrastradas se registran como deps. Sin
paquetes instalados informa de que no hay nada que hacer.

### `query` — Consultar la base de datos local

Alias: `Q`. Lista los paquetes instalados desde la base de datos local.

```bash
xpm query [FILTER] [OPTIONS]
xpm Q [FILTER] [OPTIONS]
```

| Argumento / Flag | Corta | Descripción |
|------------------|-------|-------------|
| `FILTER` | | Filtro opcional por nombre de paquete |
| `--explicit` | `-e` | Solo paquetes instalados explícitamente |
| `--deps` | `-d` | Solo paquetes instalados como dependencias |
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
parallel_downloads = 5
# parallel_upgrade_extract = true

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

`xpm <command> --help` también funciona vía clap.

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
verbosidad de los logs. `docs/CLI.md` documenta además `XPM_CONFIG`, `XPM_CACHE_DIR`,
`XPM_HOOKS_DIR`, `XPM_ALPM_HOOKS_DIRS`, `X_GEN_STATE` y `NO_COLOR`.

`docs/CLI.md` documenta una matriz de códigos de salida (0 éxito, 1 error general, 2 error de
uso, hasta 7 base de datos bloqueada). Nota: esa matriz es intención documentada más que un
contrato impuesto en el código actual; en la práctica clap reporta errores de uso, `anyhow`
reporta fallos en runtime y el resto de códigos documentados aún no los emite `main.rs`.
Verifícalo contra el código antes de depender de un código concreto.

## Referencias

- Referencia CLI existente: [`../CLI.md`](../CLI.md)
- Objetivos de fetch y layout de mirrors: [`../FETCH_TARGETS.md`](../FETCH_TARGETS.md)
- Guía rápida de install/upgrade: [`../INSTALL_AND_UPGRADE.md`](../INSTALL_AND_UPGRADE.md)
- Configuración de ejemplo: [`../../etc/xpm.conf.example`](../../etc/xpm.conf.example)
- Definición de comandos: [`../../crates/xpm/src/cli.rs`](../../crates/xpm/src/cli.rs),
  despacho: [`../../crates/xpm/src/main.rs`](../../crates/xpm/src/main.rs)
