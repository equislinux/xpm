# xpm — Plan de integración con generaciones

Contexto: X Linux versiona el sistema con **generaciones** (snapshot btrfs
inmutable + manifest por cambio; `equislinux/scripts`, `docs/GENERATIONS.md`).
Hoy `xpm` está pospuesto (ver `docs/es/future-integration.md`), pero es el
gestor de paquetes nativo de la distribución. Este documento propone los
puntos de unión para que, cuando xpm se reactive, sus transacciones sean
conscientes de las generaciones **sin acoplar xpm a x-scripts**.

## Objetivos

- Una transacción xpm correcta termina en una generación nueva (cuando las
  generaciones están disponibles); una fallida deja evidencia recuperable.
- Sin dependencia de xpm hacia el payload de aprovisionamiento: journal + hooks
  son todo el contrato.
- Historial legible por máquina, para que un manifest de generación pueda
  registrar paquetes gestionados por xpm sin parsear salida humana.

## Propuesta

### 1. Journal de transacción — **implementado** (`xpm-core::journal`)

Escribe `<db_path>/journal/<epoch>-<pid>.json` (por defecto
`/var/lib/xpm/journal/`), **antes** de tocar archivos, y lo finaliza después
(`xpm history` lo lee):

```json
{
  "schema": 1,
  "action": "install|remove|upgrade",
  "root_dir": "/",
  "started": "2026-09-30T12:00:00Z",
  "finished": "2026-09-30T12:00:04Z",
  "result": "ok|failed",
  "packages": [
    {"name": "kitty", "from": null, "to": "0.44.0-1", "repo": "x", "sha256": "...", "source": "..."}
  ],
  "scriptlets": ["post_install"],
  "error": null
}
```

Los timestamps son epoch en el JSON (`started`/`finished`); `xpm history` los
muestra como ISO-8601 (`summary()`). Cada entrada de paquete guarda
`repo`/`sha256`/`source` (desde `FILENAME`/`SHA256SUM` de la base de sync y la
URL del mirror) y el journal completo lleva `generation` cuando se pudo
enlazar. El motor de transacciones ya tiene `rollback()` y una máquina de
estados (`crates/xpm-core/src/transaction/`); el journal es su registro
persistente. `install`, `remove`, `upgrade` y `rollback` lo escriben vía
`commit_transaction` y lo finalizan como `ok`/`failed`. El registro de la base
local (versión, dependencias, provides, grupos, razón y origen) se escribe
dentro de la transacción antes de los post-hooks, así que una generación
snapshot-eada por `95-x-gen-post.hook` siempre lleva metadata consistente. Los
journals interrumpidos (`running`) se reconcilian al inicio de la siguiente
transacción.

### 2. Directorios de hooks (contrato) — **implementado** (`xpm-core::txhooks`)

`/usr/lib/xpm/hooks/pre-transaction.d/*` y `post-transaction.d/*` (override con
`XPM_HOOKS_DIR`), ejecutados en orden léxico con el entorno:

| Variable | Significado |
|----------|-------------|
| `XPM_ROOT_DIR` | Root destino |
| `XPM_ACTION` | `install`, `remove`, `upgrade` |
| `XPM_JOURNAL` | Ruta del journal de la transacción |
| `XPM_PKG_NAMES` / `XPM_PKG_VERSIONS` | Listas separadas por espacios |

Política de fallos: un fallo en un hook **pre** aborta la transacción (sin
cambios); un fallo en un hook **post** registra un aviso y nunca falla la
transacción.

`x-scripts` entregaría `10-x-gen-pre` (generación de seguridad) y
`10-x-gen-post` (`x gen new --reason xpm:<action>`) solo cuando las
generaciones estén soportadas. xpm no conoce snapshots, mirrors ni `/var/lib/x`.
El runner ya está conectado alrededor de prepare/commit; solo faltan los
scripts de hook.

**Además**, xpm ejecuta los `.hook` ALPM estilo pacman
(`/usr/share/libalpm/hooks`, `/etc/pacman.d/hooks`, override con
`XPM_ALPM_HOOKS_DIRS`): por tanto los
`10-x-gen-pre.hook`/`20-x-gen-post.hook` existentes se disparan bajo xpm sin
cambios en el payload. El matching de triggers soporta globs
`Operation`/`Type=Package`, `Depends`, `AbortOnFail` y `NeedsTargets`; los
triggers `Type=Path` solo coinciden cuando el llamador aporta las rutas del
archivo de la transacción (las operaciones a nivel de paquete no siempre las
exponen). Ver `crates/xpm-core/src/alpm_hooks/`.

### 3. Historial y rollback — **implementado**

- `xpm history [--json]` — lee el journal, lo más nuevo primero (resumen humano
  o un objeto JSON por línea). Cada transacción terminada enlaza la generación
  vigente al terminar (campo `generation`, `gen:NNNN` en el resumen). El id se
  lee de `<state>/current`; `X_GEN_STATE` sustituye el default
  `<root>/var/lib/x`. Un estado ausente o ilegible deja el campo vacío: xpm
  nunca falla porque falten generaciones.
- `xpm diff <generation>` — compara la base local viva contra
  `<state>/generations/<id>/packages.tsv` y reporta paquetes añadidos,
  eliminados y cambiados (`--json` para máquinas; `current` resuelve el id por
  defecto).
- `xpm rollback [--last|--journal <id>] [--dry-run]` — calcula la inversa de un
  journal correcto (`crates/xpm-core/src/rollback.rs`) y la reaplica como una
  transacción nueva: los installs se deshacen con removes; los removes y
  upgrades con reinstalls desde la caché (`crates/xpm-core/src/cache.rs`). Si
  falta algún paquete viejo en caché, el plan aborta **antes** de tocar el
  sistema e indica `xpm install name=version`. La recuperación completa del
  sistema sigue siendo `x gen rollback`: la propiedad de los snapshots vive en
  el payload de aprovisionamiento, no en xpm.

### 4. Salida estable para máquinas — **implementado**

`xpm query --format tsv` imprime `name<TAB>version` (`plain` por defecto); los
filtros y `--upgrades` funcionan. La razón de instalación se guarda en
`<db_path>/local/<pkg>/reason` (`explicit` o `dep`): `xpm install` la escribe
(`explicit` por defecto, `--as-deps` para dependencias; usar ambas flags es un
error) y `xpm upgrade` conserva el valor anterior. Un paquete sin archivo
`reason` (instalado antes de esta función) cuenta como `explicit`.
`--explicit`/`--deps` filtran por él.

Cada paquete instalado lleva además la metadata que necesita la restauración de
generaciones:

- `<db_path>/local/<pkg>/files` — manifiesto compatible con pacman (cabecera
  `%FILES%`, rutas relativas, directorios con `/` final) derivado del `.MTREE`
  del paquete, así que cubre archivos, directorios y symlinks. Es exactamente
  lo que consume `xgen_restore_pkg` (`scripts/install/helpers/xgen.sh`): ignora
  las líneas `%` y restaura el resto. `xpm install`/`xpm upgrade` lo escriben y
  `xpm files <pkg>` lo lee.
- `<db_path>/local/<pkg>/origin` — nombre del repositorio de origen; ausente en
  una instalación desde archivo local. `xpm info <pkg>` lo muestra (más el
  repositorio, descripción y dependencias de la entrada sync cuando la base
  está presente, con la misma prioridad de repositorios que
  `read_latest_remote_entries`).
- `<db_path>/local/<pkg>/depends` — dependencias runtime declaradas (specs
  crudos como `libc>=2.39`), registradas por `xpm install`/`xpm upgrade` desde
  el `.PKGINFO` del paquete.
- `<db_path>/local/<pkg>/provides` — nombres virtuales que provee el paquete,
  usados para resolver qué paquete instalado satisface una dependencia.

La ausencia de `reason`, `origin` o `files` (instalaciones legacy o locales)
nunca falla: por defecto son `explicit`, `None` y lista vacía. `depends` se lee
como `None` cuando falta y `provides` como vacío.

`--orphans` recorre las aristas de dependencia registradas: un paquete
`reason: dep` es huérfano cuando no es alcanzable desde ningún paquete
explícito (directa o transitivamente, sin constraints de versión y teniendo en
cuenta `provides`). Las entradas legacy sin registro `depends` nunca se
reportan porque sus aristas son desconocidas.

### 5. Pinning de versiones y downgrade

`xpm install <pkg>=<ver>` (y los objetivos de upgrade) necesitan que existan
versiones antiguas en el repositorio; eso es del lado de xpkg
(`xpkg/docs/GENERATIONS.md`: retención + `history.json`). Regla: downgrades
parciales solo para paquetes hoja; los cambios de clase kernel/glibc se
resuelven con un rollback completo de generación.

## Precondiciones (mapeadas al roadmap)

| Elemento | Estado |
|----------|--------|
| Resolver conectado al CLI | Hecho para `install` (nombres de repo + `.xp` locales) y `upgrade` (cierre de dependencias); `rollback`/`diff` implementados |
| Comandos stub (`query`, `files`, ...) | `query` (incluido `--orphans`), `files`, `info`, `search`, `history`, `diff` y `rollback` implementados |
| Endurecimiento de transacciones (`.pacnew`, hooks, tests de rollback) | Hecho: gestión de configs, ALPM hooks, journeys de upgrade/rollback |
| Inconsistencia del keyring de config | Resuelta: `effective_gpg_dir()` prefiere el directorio configurado y luego el nativo `/etc/xpm/gnupg`; el keyring de pacman es solo explícito |

La parte **journal + hooks** se apoya sobre el resolver: `install` resuelve el
cierre antes de escribir el journal, y el journal registra lo hecho.

## No objetivos

- xpm no crea snapshots, entradas de boot ni `/var/lib/x/generations`.
- Sin dependencia dura de `x-scripts`; si faltan los hooks, xpm funciona igual.

## Fases

1. ~~Journal de transacción + `xpm history --json`.~~ hecho.
2. ~~Directorios de hooks + contrato de entorno.~~ runner hecho (scripts de
   hook en x-scripts pendientes; entorno `XPM_*` cubierto por tests unitarios).
3. ~~`xpm query --format tsv`.~~ hecho.
4. ~~`xpm rollback --last`~~ hecho (transacción inversa desde la caché,
   `--dry-run`, `--journal <id>`); ~~`xpm diff`~~ hecho (comparación de
   `packages.tsv`, `--json`); ~~`history` enlaza ids de generación~~ hecho
   (leído de `<state>/current` tras los post-hooks);
   ~~metadata de razón de instalación~~ hecho (sección 4: archivo `reason`,
   `--explicit/--deps`); ~~procedencia `origin` + manifiesto `files`~~ hecho
   (sección 4: `local/<pkg>/origin` y manifiesto `%FILES%` desde `.MTREE`, más
   `xpm files`/`xpm info`); ~~`--orphans`~~ hecho (aristas registradas al
   instalar).
5. Pinning de versiones consumido desde el índice de historial de xpkg.

Ver también: `../scripts/docs/GENERATIONS.md` (motor),
`../xpkg/docs/GENERATIONS.md` (retención de versiones).
