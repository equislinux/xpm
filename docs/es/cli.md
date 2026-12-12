# Referencia CLI de xpm

Referencia completa de comandos, flags, aliases y formas de invocación de xpm.
La versión en inglés está en [`../en/cli.md`](../en/cli.md).

## Contenido

- [Flags globales](#flags-globales)
- [Comandos](#comandos) — sync, install, remove, upgrade, import-pacman, check,
  history, rollback, diff, query, search, info, files, repo, usage, build,
  bootstrap, mark, deptest, groups, list, clean, file-db, kavrion
- [Configuración](#configuración)
- [Compatibilidad con pacman](#matriz-de-compatibilidad-con-pacman)
- [Barras de progreso](#barras-de-progreso)
- [Variables de entorno](#variables-de-entorno)
- [Códigos de salida](#códigos-de-salida)
- [Ver también](#ver-también)

---

## Flags globales

Estas flags se aceptan en cualquier subcomando.

| Flag | Corta | Valor | Descripción |
|------|-------|-------|-------------|
| `--config` | `-c` | `PATH` | Ruta al archivo de configuración (por defecto `/etc/xpm.conf`) |
| `--verbose` | `-v` | — | Aumenta la verbosidad (`-v`, `-vv`, `-vvv`) |
| `--no-confirm` | — | — | Omite confirmaciones (alias `--noconfirm`) |
| `--root` | `-r` | `PATH` | Root de instalación alternativo |
| `--sysroot` | — | `PATH` | Opera sobre un sistema invitado montado |
| `--dbpath` | `-b` | `PATH` | Directorio alternativo de bases de datos |
| `--cachedir` | — | `PATH` | Directorio alternativo de caché |
| `--no-color` | — | — | Desactiva la salida con color |
| `--no-alpm-hooks` | — | — | Omite los `.hook` ALPM estilo pacman en esta transacción |
| `--shell-integration` | — | — | Activa shims en `~/.local/bin` y edición de rc para roots no-root |
| `--no-shell-integration` | — | — | Desactiva la integración de shell (default) |
| `--scriptlets` | — | `MODE` | Política de scriptlets: `auto`, `skip` o `require` |
| `--noscriptlet` | — | — | Alias de `--scriptlets skip` |
| `--noprogressbar` | — | — | Desactiva el progreso (flag de compatibilidad oculta) |
| `--no-pacman-mirror` | — | — | No-op obsoleto y oculto |
| `--version` | `-V` | — | Imprime la versión de xpm |
| `--help` | `-h` | — | Imprime la ayuda |

---

## Comandos

### `sync` — Sincronizar bases de paquetes

Refresca las bases desde los repositorios configurados. `.db` es obligatoria y
`.files` es best-effort.

```bash
xpm sync [OPTIONS]
xpm Sy [OPTIONS]          # alias estilo pacman
```

| Flag | Corta | Descripción |
|------|-------|-------------|
| `--force` | `-f` | Ignora validadores ETag/If-Modified-Since y descarga ambas bases |

Comportamiento:

- `.db` y `.files` se descargan en paralelo desde el mismo mirror.
- El sync HTTP envía `If-None-Match`/`If-Modified-Since`. Un `304` solo se
  acepta si el archivo local coincide con el SHA-256 guardado al verificar.
- Los validadores están asociados al mirror que los emitió; cambiar de mirror
  fuerza una descarga completa.
- Un `.db` nuevo marca `.files` como stale. `upgrade` omite `.files` en su sync
  interno; `xpm file-db` lo refresca automáticamente.
- Un fallo de `.files` conserva la lista anterior y no falla el sync.

**Ejemplos:**

```bash
xpm sync                  # Sincronizar todas las bases
xpm sync --force          # Forzar refresh completo
xpm Sy -f                 # Igual, estilo pacman
```

---

### `install` — Instalar paquetes

Instala uno o más paquetes desde las bases sync. Las dependencias se resuelven
con el solver SAT. Los argumentos que apuntan a un archivo `.xp` o
`.pkg.tar.*` existente se instalan desde disco (`origin=local`) y pueden
mezclarse con nombres de repositorio (`name`, `name=version` o
`name>=version`).

```bash
xpm install <PACKAGES>... [OPTIONS]
xpm S <PACKAGES>... [OPTIONS]    # alias estilo pacman
```

| Flag | Corta | Descripción |
|------|-------|-------------|
| `--download-only` | `-w` | Descarga paquetes sin instalar |
| `--as-deps` | — | Marca los paquetes como dependencias |
| `--as-explicit` | — | Marca los paquetes como explícitos |
| `--needed` | — | Omite paquetes ya instalados en la misma versión |
| `--no-optional` | — | Flag de compatibilidad; las dependencias opcionales no se instalan automáticamente |
| `--print` | `-p` | Imprime el plan resuelto sin descargar ni instalar |
| `--overwrite` | — | Permite archivos en conflicto que casen con PATTERN (repetible, `!` niega) |
| `--ignoregroup` | — | Aceptado por compatibilidad pacman; solo lo aplica `xpm upgrade` |
| `--assume-installed` | — | Asume `PKG=VER` instalado durante la resolución |
| `--force` | — | Anula reglas `block` de la política de kernels en esta instalación (nunca `deny`) |

**Ejemplos:**

```bash
xpm install firefox               # Instalar un paquete
xpm install vim neovim tmux       # Instalar varios
xpm S -w linux linux-headers      # Solo descargar
xpm install --as-deps libfoo      # Instalar como dependencia
```

---

### `remove` — Eliminar paquetes

Elimina paquetes instalados del sistema.

```bash
xpm remove <PACKAGES>... [OPTIONS]
xpm R <PACKAGES>... [OPTIONS]    # alias estilo pacman
```

| Flag | Corta | Descripción |
|------|-------|-------------|
| `--recursive` | `-s` | Elimina dependencias no necesarias; repite (`-ss`) para incluir explícitas |
| `--nodeps` | `-d` | Ignora versiones de dependencias (`-d`) o todas las comprobaciones (`-dd`) |
| `--cascade` | — | Elimina paquetes que dependen de los objetivos (`-Rc`) |
| `--unneeded` | `-u` | Conserva objetivos aún requeridos por otro paquete (`-Ru`) |
| `--nosave` | `-n` | Elimina también archivos de configuración (purga) |
| `--force` | — | Elimina paquetes protegidos y anula reglas `protect` de la política (nunca `deny`) |

**Ejemplos:**

```bash
xpm remove firefox                # Eliminar un paquete
xpm R -s vim                      # Eliminar con dependencias no usadas
xpm remove -n --recursive pkg     # Purgar con dependencias
```

---

### `upgrade` — Actualización del sistema

Actualiza todos los paquetes instalados a la última versión.

```bash
xpm upgrade [OPTIONS]
xpm Su [OPTIONS]          # alias estilo pacman
```

| Flag | Corta | Descripción |
|------|-------|-------------|
| `--force` | — | Fuerza la reinstalación de paquetes ya al día y anula reglas `block` de la política |
| `--ignore` | — | Omite paquetes concretos (repetible) |
| `--print` | `-p` | Imprime el plan sin descargar ni instalar |
| `--download-only` | `-w` | Descarga sin confirmar la actualización |
| `--overwrite` | — | Permite archivos en conflicto que casen con PATTERN (repetible, `!` niega) |
| `--ignoregroup` | — | Omite upgrades de paquetes del GROUP (repetible) |
| `--assume-installed` | — | Asume `PKG=VER` instalado durante la resolución |

**Ejemplos:**

```bash
xpm upgrade                       # Actualización completa
xpm Su --ignore linux             # Actualizar omitiendo linux
xpm upgrade --ignore pkg1 --ignore pkg2
```

---

### `import-pacman` — Adoptar la base local de pacman

Importa los paquetes instalados desde la base local de pacman a la base local
de xpm. La base de pacman no se modifica.

```bash
xpm import-pacman [--from /var/lib/pacman/local] [--force]
```

| Flag | Descripción |
|------|-------------|
| `--from PATH` | Directorio local de pacman (por defecto `/var/lib/pacman/local`) |
| `--force` | Sobrescribe entradas ya existentes |

xpm nunca escribe la base local de pacman en operaciones normales.
`import-pacman` es una migración de una sola dirección; los hooks ALPM que
consultan `pacman -Q...` corren con un shim temporal respaldado por la base de
xpm.

---

### `check` — Verificar o reparar archivos instalados

Verifica los archivos instalados contra la base local, o reconstruye un
manifiesto `files` corrupto desde el `.MTREE` guardado. Reparar manifiestos no
toca los archivos instalados.

```bash
xpm check [--full] [PACKAGE...]
xpm check --repair [PACKAGE...]
xpm Qk [--full] [PACKAGE...]
```

| Flag | Descripción |
|------|-------------|
| `--full` | Verifica también hashes, modos y enlaces simbólicos del `.MTREE` |
| `--repair` | Reescribe los manifiestos `files` desde `.MTREE` (incompatible con `--full`) |

---

### `history` — Journal de transacciones

Muestra las transacciones registradas, la más nueva primero. Cada `install`,
`remove`, `upgrade` y `rollback` escribe una entrada JSON bajo
`<db_path>/journal/<epoch>-<pid>.json` antes de tocar el filesystem y la
finaliza como `ok`/`failed` tras el commit. Cada entrada de paquete guarda
`repo`/`sha256`/`source`, y las transacciones terminadas enlazan la generación
vigente al terminar (`generation`, mostrada como `gen:NNNN`; leída de
`<state>/current`, con override `X_GEN_STATE`). Los hooks
`pre-transaction.d`/`post-transaction.d` (default `/usr/lib/xpm/hooks`, override
`XPM_HOOKS_DIR`) corren alrededor con `XPM_ROOT_DIR`, `XPM_ACTION`,
`XPM_JOURNAL`, `XPM_PKG_NAMES` y `XPM_PKG_VERSIONS`; también corren los hooks
ALPM de `/usr/share/libalpm/hooks` y `/etc/pacman.d/hooks`. Ver
[`generations.md`](generations.md).

```bash
xpm history [OPTIONS]
```

| Flag | Descripción |
|------|-------------|
| `--json` | Emite un objeto JSON por transacción (consumo por máquinas) |

**Ejemplos:**

```bash
xpm history                # Resumen humano (timestamps ISO-8601)
xpm history --json         # Una línea JSON por transacción
```

Las transacciones que quedan en estado `running` (por ejemplo tras un crash)
permanecen en el journal como evidencia. El siguiente
`install`/`upgrade`/`remove`/`rollback` las reconcilia antes de hacer nada:
la metadata del paquete se reconstruye desde el paquete cacheado y el journal
se finaliza como `recovered` (o `failed` si el paquete ya no está en caché).
`rollback` sigue encargándose del revert a nivel de paquete y la capa de
generaciones (`x gen rollback`) del sistema completo.

---

### `rollback` — Deshacer la última transacción

Calcula la inversa de la transacción correcta más reciente y la reaplica usando
la caché local: los installs se deshacen con removes; los removes y upgrades
con reinstalls de las versiones antiguas registradas
(`<cache_dir>/name-version-*.{xp,pkg.tar.zst}`). Si falta algún paquete en
caché, el plan aborta **antes** de cambiar nada e indica
`xpm install name=version`. Solo a nivel de paquete: la recuperación completa
del sistema sigue siendo `x gen rollback`.

```bash
xpm rollback [OPTIONS]
```

| Flag | Descripción |
|------|-------------|
| `--last` | Deshace la transacción correcta más reciente (default) |
| `--journal <ID>` | Deshace un journal concreto (ver `xpm history`) |
| `--dry-run` | Imprime el plan inverso sin cambiar nada |

**Ejemplos:**

```bash
xpm rollback --dry-run            # Ver qué se desharía
xpm rollback --last               # Deshacer la última transacción
xpm rollback --journal 1727900000-1234
```

---

### `diff` — Comparar contra una generación

Compara la base local viva contra el `packages.tsv` de una generación
(`<state>/generations/<id>/packages.tsv`) y reporta paquetes añadidos,
eliminados y cambiados. Usa `current` para la generación por defecto leída de
`<state>/current`. El directorio de estado es `<root>/var/lib/x` salvo override
`X_GEN_STATE`; un estado ilegible solo de root produce un error claro.

```bash
xpm diff <GENERATION> [OPTIONS]
```

| Flag | Descripción |
|------|-------------|
| `--json` | Emite el diff como un único objeto JSON |

**Ejemplos:**

```bash
xpm diff 0003
xpm diff current --json
```

---

### `query` — Consultar la base local

Consulta la base local de paquetes instalados.

```bash
xpm query [FILTER] [OPTIONS]
xpm Q [FILTER] [OPTIONS]         # alias estilo pacman
```

| Flag | Corta | Descripción |
|------|-------|-------------|
| `--format` | — | Formato de salida: `plain` (default) o `tsv` |
| `--explicit` | `-e` | Solo paquetes instalados explícitamente |
| `--deps` | `-d` | Solo paquetes instalados como dependencias |
| `--search` | — | Trata `FILTER` como subcadena en vez de nombre exacto |
| `--quiet` | `-q` | Imprime solo nombres de paquete |
| `--owner` | — | Encuentra el paquete instalado propietario de `PATH` |
| `--foreign` | `-m` | Paquetes ausentes de todas las bases sync configuradas |
| `--native` | `-n` | Paquetes presentes en alguna base sync |
| `--file` | — | Consulta un archivo de paquete en vez de la base local |
| `--changelog` | — | Muestra el changelog guardado de un paquete instalado |
| `--unrequired` | — | Paquetes que ningún otro instalado requiere directamente |
| `--orphans` | `-t` | Paquetes huérfanos (ya no requeridos) |
| `--upgrades` | `-u` | Paquetes con actualizaciones disponibles |

**Argumento posicional:**

| Argumento | Descripción |
|-----------|-------------|
| `FILTER` | Filtro opcional por nombre (exacto por defecto) |

**Ejemplos:**

```bash
xpm query                         # Listar todos los instalados
xpm Q -e                          # Solo explícitos
xpm query --orphans               # Buscar huérfanos
xpm Q -u                          # Listar actualizables
xpm query vim                     # Filtrar por nombre
```

---

### `search` — Buscar paquetes

Busca paquetes en las bases sync o local.

```bash
xpm search <QUERY> [OPTIONS]
xpm Ss <QUERY> [OPTIONS]         # alias estilo pacman
```

| Flag | Corta | Descripción |
|------|-------|-------------|
| `--local` | `-l` | Busca en la base local en vez de sync |

**Ejemplos:**

```bash
xpm search firefox                # Buscar en sync
xpm Ss "text editor"              # Buscar por descripción
xpm search --local vim            # Buscar instalados
```

---

### `info` — Información de paquete

Muestra información detallada de un paquete instalado: nombre, versión, razón
de instalación (`explicit`/`dep`) y repositorio de origen. Cuando la base sync
está disponible, añade descripción y dependencias del repositorio (gana el de
mayor prioridad, mismo orden que `xpm query --upgrades`). Para paquetes no
instalados muestra solo la entrada sync.

```bash
xpm info <PACKAGE> [OPTIONS]
xpm Si <PACKAGE> [OPTIONS]       # alias estilo pacman
```

| Flag | Corta | Descripción |
|------|-------|-------------|
| `--local` | `-l` | Consulta solo la base local (sin enriquecer con sync) |

**Ejemplos:**

```bash
xpm info linux                    # Info local + descripción/deps sync
xpm Si firefox                    # Igual, estilo pacman
xpm info --local vim              # Solo metadata instalada
```

**Salida (paquete instalado):**

```
Name            : kitty
Version         : 0.44.0-1
Install Reason  : explicit
Origin          : x
Repository      : x
Description     : A cross-platform, fast, feature full, GPU based terminal emulator
Depends On      : glfw  libglvnd  wayland
```

Las instalaciones legacy sin archivos `reason`/`origin` usan `explicit` y
`unknown` por defecto en vez de fallar.

---

### `files` — Listar archivos de un paquete

Lista los archivos de un paquete instalado desde
`<db_path>/local/<pkg>/files`. El manifiesto es compatible con pacman: se
deriva del `.MTREE` del paquete, así que incluye directorios (con `/` final) y
symlinks. Es el mismo manifiesto que consume `x gen restore --pkg`.

```bash
xpm files <PACKAGE>
xpm Ql <PACKAGE>                 # alias estilo pacman
```

**Ejemplos:**

```bash
xpm files bash                    # Listar archivos de bash
xpm Ql linux                      # estilo pacman
```

**Salida:**

```
usr/
usr/bin/
usr/bin/bash
```

---

### `repo` — Gestión de repositorios

Gestiona repositorios de paquetes (añadir, eliminar, listar).

```bash
xpm repo <ACTION>
```

#### `repo list`

Lista todos los repositorios activos (predefinidos + añadidos por el usuario).

```bash
xpm repo list
```

#### `repo add`

Añade un repositorio temporal de usuario.

```bash
xpm repo add <NAME> <URL>
```

| Argumento | Descripción |
|-----------|-------------|
| `NAME` | Identificador del repositorio (por ejemplo `my-repo`) |
| `URL` | URL del mirror (por ejemplo `https://example.com/repo/os/x86_64`) |

**Ejemplos:**

```bash
xpm repo add chaotic-aur https://cdn-mirror.chaotic.cx/$repo/$arch
xpm repo add x-repo https://equislinux.github.io/x-repo/$arch
```

#### `repo remove`

Elimina un repositorio añadido por el usuario.

```bash
xpm repo remove <NAME>
```

---

### `usage` — Ayuda detallada

Muestra ayuda detallada del conjunto o de un tema/comando.

```bash
xpm usage [TOPIC]
```

| Tema | Descripción |
|------|-------------|
| (ninguno) | Resumen general y referencia rápida |
| `commands` | Lista todos los comandos disponibles |
| `config` | Formato y opciones del archivo de configuración |
| `repos` | Configuración y gestión de repositorios |
| `<command>` | Ayuda detallada de un comando |

**Ejemplos:**

```bash
xpm usage                         # Ayuda general
xpm usage install                 # Ayuda extendida de install
xpm usage config                  # Ayuda de configuración
xpm usage repos                   # Ayuda de repositorios
xpm help check                    # ayuda clap de un subcomando
xpm check --help                  # la misma ayuda clap desde el subcomando
```

---

### `build` — Construir paquetes desde fuentes

Construye un paquete fuente con `makepkg` a través de `xpm-makepkg` y recoge
los artefactos.

```bash
xpm build [DIR] [OPTIONS] [-- MAKEPKG_ARGS...]
```

`DIR` es un directorio que contiene `PKGBUILD` (default: `.`).

| Flag | Valor | Descripción |
|------|-------|-------------|
| `--pkgdest` | `PATH` | Directorio de salida (default `<DIR>/.xpm-packages`) |
| `--srcdest` | `PATH` | Caché de fuentes de makepkg |
| `--builddir` | `PATH` | Directorio de build de makepkg |
| `--nocheck` | — | Omite la función `check()` |
| `--clean` | — | Borra paquetes existentes de `--pkgdest` antes de construir |
| `--chroot` | — | Construye en un chroot limpio |
| `--chroot-dir` | `PATH` | Directorio de plantilla compartida (default `/var/lib/archbuild/xpm-aur`) |
| `--chroot-install` | `PKG` | Instala un paquete oficial en el chroot (repetible) |
| `--nodeps` | — | Pasa `--nodeps` a makepkg; instala las dependencias tú mismo |
| `--chroot-refresh` | — | Fuerza un refresh de la plantilla |
| `--chroot-ttl` | `DAYS` | Antigüedad máxima de la plantilla (default 7; 0 = cada build) |
| `--preinstall` | `PKG` | Instala un paquete local en el chroot (repetible) |
| `--install` | — | Instala los paquetes construidos con xpm |
| `--as-deps` / `--as-explicit` | — | Razón de instalación para `--install` |
| `--json` | `PATH` | Escribe el resultado del build como JSON |
| `--` | | Pasa los argumentos restantes a makepkg |

**Ejemplos:**

```bash
xpm build .
xpm build ./pkg --chroot --install
xpm build --json result.json -- --skippgpcheck
```

---

### `bootstrap` — Preparar un root vacío

Instala el sistema base en el root configurado sin pacman ni pacstrap. Primero
se preparan el filesystem, `/bin/bash` y el keyring; el resto de paquetes se
instalan con el motor de transacciones normal.

```bash
xpm bootstrap [PACKAGES]...
```

`PACKAGES` usa `base-devel` por defecto. El root destino sale de `--root` o de
`root_dir` en la configuración.

**Ejemplos:**

```bash
xpm --root /mnt bootstrap
xpm --root /mnt bootstrap base linux linux-firmware
```

---

### `mark` — Cambiar la razón de instalación

Cambia un paquete instalado entre `explicit` y `dep` sin reinstalarlo.

```bash
xpm mark --as-deps <PACKAGES>...
xpm mark --as-explicit <PACKAGES>...
xpm D --as-deps <PACKAGES>...
```

Se requiere al menos una de `--as-deps` o `--as-explicit`.

---

### `deptest` — Probar especificaciones de dependencia

Comprueba si las especificaciones de dependencia están satisfechas por los
paquetes instalados.

```bash
xpm deptest <DEPENDENCIES>...
xpm T <DEPENDENCIES>...
```

**Ejemplos:**

```bash
xpm deptest glibc>=2.39 bash
xpm T libfoo.so=1-64
```

---

### `groups` — Listar grupos de paquetes

Lista grupos y miembros desde las bases sync o local.

```bash
xpm groups [GROUP] [OPTIONS]
```

| Flag | Corta | Descripción |
|------|-------|-------------|
| `--local` | — | Usa la base local en vez de sync |
| `--quiet` | `-q` | Imprime solo nombres de paquete |
| `--names` | — | Sin grupo, imprime nombres de grupo en vez de miembros |

---

### `list` — Listar paquetes disponibles

Lista paquetes de las bases sync, opcionalmente restringido a un repositorio.

```bash
xpm list [REPO] [OPTIONS]
```

| Flag | Corta | Descripción |
|------|-------|-------------|
| `--quiet` | `-q` | Imprime solo nombres de paquete |

---

### `clean` — Eliminar paquetes de la caché

Elimina archivos de paquete de la caché. Sin `--all`, solo elimina los que no
corresponden a una versión instalada.

```bash
xpm clean [--all]
```

| Flag | Descripción |
|------|-------------|
| `--all` | Elimina todos los paquetes cacheados, incluidas las versiones instaladas |

**Ejemplos:**

```bash
xpm clean           # Eliminar paquetes no instalados de la caché
xpm clean --all     # Vaciar la caché de paquetes
```

---

### `file-db` — Consultar las bases de archivos de sync

Busca rutas en las bases `.files` de sync, o lista los archivos de un paquete.

```bash
xpm file-db [OPTIONS] [TARGETS]...
xpm -F [OPTIONS] [TARGETS]...
```

| Flag | Corta | Descripción |
|------|-------|-------------|
| `--refresh` | `-y` | Refresca bases primero; repite (`-yy`) para forzar |
| `--list` | `-l` | Trata los objetivos como paquetes y lista sus archivos |
| `--quiet` | `-q` | Imprime solo `repo/paquete` |
| `--repo` | — | Restringe a un repositorio |

Cuando la base local `.files` está stale (por ejemplo tras un `upgrade`), el
comando la refresca automáticamente antes de responder.

**Ejemplos:**

```bash
xpm -F usr/bin/bash
xpm -Fy usr/bin/bash
xpm -Fl bash
xpm -Fq usr/bin/bash
```

---

### `kavrion` — Política, perfiles y módulos de Kavrion

Consulta la política de kernels Kavrion, el perfil activo, el proveedor de
`linux` y los módulos KMA instalados. Todos los comandos respetan `--root` y
las rutas de configuración. Solo `profile` y `modules index` modifican el
sistema.

La integración Kavrion es opt-in: un xpm genérico no carga la política, no
filtra candidatos, no bloquea `linux`, no omite scriptlets/hooks ni ejecuta
acciones Kavrion. El modo se activa con `XPM_KAVRION=1`, definiendo
`XPM_KERNEL_POLICY`/`XPM_KAVRION_PROFILE`, con `<root>/etc/kavrion/profile` o
con `<root>/usr/share/kavrion/kernel-policy/policy.toml`; `XPM_KAVRION=0` lo
desactiva explícitamente. Los comandos siguientes siguen disponibles como
diagnóstico cuando está desactivado, y `status` muestra `enabled`/`activation`.

```bash
xpm kavrion status [--json]
xpm kavrion profile [NAME] [--dry-run] [--json]
xpm kavrion policy [show|check|rules] [--json]
xpm kavrion modules [list|index|check] [--json]
xpm kavrion providers [--json]
```

| Subcomando | Descripción |
|------------|-------------|
| `status` | `enabled`/`activation`, perfil activo, ruta/estado de la política, proveedor, módulos y paquetes protegidos |
| `profile` | Consulta, simulación o cambio atómico de `<root>/etc/kavrion/profile`; valida el nombre contra la política |
| `policy` | `show` (por defecto), `check` (sale con 1 si la política no valida) o `rules` |
| `modules` | `list` (por defecto), `index` (`modules.dep` atómico e idempotente) o `check` (metadata, kernel y ABI) |
| `providers` | Mapeo `linux` -> proveedor y kernels/patrones bloqueados |

```bash
xpm kavrion status
xpm kavrion profile arch-compat --dry-run
xpm kavrion policy check
xpm kavrion modules check --json
xpm kavrion modules index
xpm kavrion providers --json
```

Los paquetes de módulo instalan `<kernel>/<name>.kmod` y
`<kernel>/<name>.toml` bajo `/usr/lib/kavrion/modules`. El índice escribe una
línea estable por módulo: `name<TAB>version<TAB>kernel<TAB>kernel/name.kmod`.
Consulta [Integración con Kavrion](kavrion-integration.md) para el esquema de
metadatos, la validación y el diagnóstico de `linux` versionado.

## Configuración

`/etc/xpm.conf` es TOML. El ejemplo completo está en
[`etc/xpm.conf.example`](../../etc/xpm.conf.example).

| Opción | Default | Descripción |
|--------|---------|-------------|
| `root_dir` | `/` | Root de instalación |
| `db_path` | `/var/lib/xpm/` | Bases local y sync |
| `cache_dir` | `/var/cache/xpm/pkg/` | Caché de paquetes |
| `log_file` | `/var/log/xpm.log` | Log de transacciones |
| `gpg_dir` | `/etc/xpm/gnupg/` | Directorio del keyring |
| `hold_pkg` | `[]` | Paquetes que nunca se actualizan |
| `ignore_pkg` | `[]` | Paquetes omitidos en upgrades |
| `ignore_group` | `[]` | Grupos omitidos en upgrades |
| `architecture` | autodetectada | Arquitectura destino |
| `sig_level` | `optional` | Firmas de paquete: `required` / `optional` / `never` |
| `database_sig_level` | usa `sig_level` | Firmas de bases |
| `color` | `true` | Salida con color |
| `parallel_downloads` | `10` | Descargas concurrentes |
| `parallel_upgrade_extract` | `false` | Extracción paralela opt-in de upgrades seguros |
| `check_space` | `true` | Comprueba espacio libre |
| `alpm_hooks` | `true` | Ejecuta hooks ALPM estilo pacman |
| `shell_integration` | `false` | Crea shims en `~/.local/bin` para roots no-root |
| `scriptlet_mode` | `auto` | Scriptlets: `auto` / `skip` / `require` |

Cada bloque `[[repo]]` acepta `name`, una lista ordenada `server` (se expanden
`$repo` y `$arch`) y overrides opcionales `sig_level` / `database_sig_level`.
Gana el primer repositorio que provee el paquete; el orden de mirrors dentro
de un repositorio es preferencia/fallback.

---

## Matriz de compatibilidad con pacman

xpm acepta los nombres nativos y los aliases cortos estilo pacman. La matriz
cubre los mapeos principales; ver `xpm --help` para la lista completa.

| Comando xpm | Equivalente pacman | Notas |
|-------------|--------------------|-------|
| `xpm sync` / `xpm Sy` | `pacman -Sy` | Sincronizar bases |
| `xpm install <pkg>` / `xpm S` | `pacman -S` | Instalar paquetes |
| `xpm install --needed` | `pacman -S --needed` | Omitir paquetes al día |
| `xpm install -w` | `pacman -Sw` | Solo descargar |
| `xpm upgrade` / `xpm Su` | `pacman -Su` | Actualizar instalados |
| `xpm upgrade -w` | `pacman -Suw` | Solo descargar upgrades |
| `xpm remove` / `xpm R` | `pacman -R` | Eliminar paquetes |
| `xpm remove -s` | `pacman -Rs` | Eliminar dependencias no usadas |
| `xpm remove --cascade` | `pacman -Rc` | Eliminar paquetes dependientes |
| `xpm remove -u` | `pacman -Ru` | Conservar objetivos aún requeridos |
| `xpm remove -n` | `pacman -Rn` | Purgar archivos de configuración |
| `xpm import-pacman` | migración `pacman -Q` | Importación local de una dirección |
| `xpm check` / `xpm Qk` | `pacman -Qk` | Verificar archivos instalados |
| `xpm check --full` | `pacman -Qkk` | Verificar hashes, modos y enlaces |
| `xpm check --repair` | — | Reconstruir manifiestos `files` corruptos |
| `xpm mark` / `xpm D` | `pacman -D` | Cambiar razón de instalación |
| `xpm deptest` / `xpm T` | `pacman -T` | Probar dependencias |
| `xpm file-db` / `xpm -F` | `pacman -F` | Consultar bases de archivos |
| `xpm list` / `xpm -Sl` | `pacman -Sl` | Listar paquetes sync |
| `xpm groups` / `xpm -Sg` | `pacman -Sg` | Listar grupos |
| `xpm clean` / `xpm -Sc` | `pacman -Sc` | Eliminar caché no instalada |
| `xpm clean --all` / `xpm -Scc` | `pacman -Scc` | Eliminar toda la caché |
| `xpm query` / `xpm Q` | `pacman -Q` | Consultar base local |
| `xpm query -e` | `pacman -Qe` | Paquetes explícitos |
| `xpm query -d` | `pacman -Qd` | Paquetes dependencia |
| `xpm query -u` | `pacman -Qu` | Paquetes actualizables |
| `xpm query --owner PATH` | `pacman -Qo` | Propietario de una ruta |
| `xpm query --foreign` | `pacman -Qm` | Paquetes foreign |
| `xpm query --native` | `pacman -Qn` | Paquetes nativos |
| `xpm query --file PATH` | `pacman -Qp` | Consultar archivo de paquete |
| `xpm query --changelog` | `pacman -Qc` | Changelog instalado |
| `xpm query --unrequired` | `pacman -Qt` | Paquetes no requeridos |
| `xpm query --orphans` | `pacman -Qdt` | Paquetes huérfanos |
| `xpm search` / `xpm Ss` | `pacman -Ss` | Buscar en sync |
| `xpm info` / `xpm Si` | `pacman -Si` | Información de paquete |
| `xpm files` / `xpm Ql` | `pacman -Ql` | Listar archivos |

Comandos solo de xpm sin equivalente directo en pacman: `build`, `bootstrap`,
`history`, `rollback`, `diff` y `usage`. `xpm build`/`bootstrap` son puntos de
entrada de build y bootstrap; `repo` gestiona repositorios de xpm.

El manejo de configuración sigue a pacman: las entradas `backup` de `.PKGINFO`
reciben `.pacnew` al instalar/actualizar y `.pacsave` al eliminar (`--nosave`
desactiva esto último).

---

## Barras de progreso

El progreso se renderiza por fase, nunca como una línea combinada
`download | verify | extract`:

| Fase | Relleno | Ejemplo |
|------|---------|---------|
| Descargas (por paquete y agregadas) | `x` | `[xxxxxxxxxx----------]` |
| Verificación | `/` | `Verifying signatures [//////////----------]` |
| Install/upgrade | `/` | `Installing packages [//////////----------]` |
| Eliminación | `/` | `Removing packages [//////////----------]` |
| xpm-aur sync/resolve | `x` | `[xxxxxxxxxx----------]` |
| xpm-aur checkout/build/install | `/` | `[//////////----------]` |

`--noprogressbar` (compatible con pacman) y `XPM_NO_PROGRESS=1` desactivan el
renderizado.

## Variables de entorno

| Variable | Descripción |
|----------|-------------|
| `XPM_KAVRION` | `1` fuerza el modo Kavrion, `0` lo desactiva; sin definir usa la detección por root/perfil |
| `XPM_KERNEL_POLICY` | Fichero de política explícito; definirlo activa el modo Kavrion |
| `XPM_KERNEL_POLICY_DIR` | Directorio de overrides de la política activa (default `<root>/etc/kavrion/kernel-policy.d`) |
| `XPM_KAVRION_PROFILE` | Override del perfil activo; definirlo activa el modo Kavrion |
| `XPM_HOOKS_DIR` | Override del root de hooks de transacción (default `/usr/lib/xpm/hooks`) |
| `XPM_ALPM_HOOKS_DIRS` | Directorios `.hook` ALPM separados por `:` (default `/usr/share/libalpm/hooks:/etc/pacman.d/hooks`) |
| `XPM_PACMAN_SHIM` | `0` desactiva el shim temporal de consultas pacman usado por hooks ALPM |
| `XPM_ALPM_HOOKS_NO_CHROOT` | `1` ejecuta hooks ALPM sin chroot a `--root` |
| `XPM_EXTRACT_WORKERS` | Override del límite de workers de extracción (default `min(CPUs disponibles, 8)`) |
| `XPM_NO_PROGRESS` | Desactiva el progreso (`1`) |
| `X_GEN_STATE` | Directorio de estado de generaciones (default `<root>/var/lib/x`) usado por `history`/`diff` |
| `RUST_LOG` | Nivel de logging (por ejemplo `debug`, `trace`) |
| `http_proxy` / `https_proxy` / `no_proxy` | Proxy del cliente HTTP |

`XPM_CONFIG`, `XPM_CACHE_DIR` y `NO_COLOR` no los lee xpm actualmente; usa
`--config`, `--cachedir` y `--no-color`.

---

## Códigos de salida

| Código | Descripción |
|--------|-------------|
| `0` | Éxito |
| `1` | Fallo de runtime (no encontrado, resolver/conflicto, firma, transacción, check, etc.) |
| `2` | Argumentos o uso del CLI inválidos (clap) |

xpm actualmente emite `0`, `1` y `2`; cualquier otro código debe tratarse como
fallo.

---

## Ver también

- [Índice de documentación](README.md)
- [Guía de uso](usage.md) / [Usage (English)](../en/usage.md)
- [Arquitectura](architecture.md) / [Architecture (English)](../en/architecture.md)
- [Configuración de ejemplo](../../etc/xpm.conf.example)
- [Destinos de fetch](fetch-targets.md)
- [ROADMAP](../../ROADMAP.md)
