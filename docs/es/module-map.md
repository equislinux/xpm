# xpm — Mapa de módulos

Este documento es el índice rápido del árbol de código de `xpm`. Sirve para
localizar el módulo que posee un comportamiento antes de abrir un archivo. El
layout sigue tres reglas:

1. **Una responsabilidad por módulo.** Los archivos que crecieron más de unos
   cientos de líneas se dividieron por funcionalidad, no por número de líneas.
2. **Los tests viven junto al código que prueban.** Un `tests.rs` (o carpeta
   `tests/`) dentro de un módulo es siempre el cuerpo de tests unitarios de ese
   módulo; los archivos de producción no contienen bloques de test inline.
3. **Los helpers compartidos pequeños tienen un solo hogar.** Shell quoting,
   confirmaciones, lectores de paquetes instalados y helpers de transacción se
   centralizan en vez de duplicarse entre comandos.

Para la arquitectura de alto nivel del gestor de paquetes, ver
[`architecture.md`](architecture.md).

---

## Workspace

| Crate | Ruta | Rol |
|-------|------|-----|
| `xpm` | `crates/xpm` | Frontend CLI: parsing de argumentos, carga de config y handlers |
| `xpm-core` | `crates/xpm-core` | Motor: formatos ALPM, resolver, hooks, transacciones y repositorios |
| `xpm-makepkg` | `crates/xpm-makepkg` | Builds desde fuentes: invocación de `makepkg` y ciclo de chroot limpio |
| `xpm-progress` | `crates/xpm-progress` | Renderizado de progreso compartido entre crates |

---

## `crates/xpm` — frontend CLI

```
src/
├── main.rs                     Entrada del proceso: SIGPIPE, clap, logging, dispatch
├── cli/                        Definiciones clap
│   ├── mod.rs                  Cli, Command, aliases
│   └── args/                   Structs de argumentos por comando
├── app/
│   ├── config.rs               Descubrimiento de config, puente pacman.conf y overrides
│   └── logging.rs              Configuración de tracing desde -v / RUST_LOG
├── commands/
│   ├── mod.rs                  Lista de módulos, imports compartidos y dispatch()
│   ├── common.rs               confirm_action/confirm_replace, paths y exit_with
│   ├── installed.rs            Lectores de DB local/sync y manifiestos de transacción
│   ├── transaction.rs          Orquestación de hooks/journal/commit y recuperación
│   ├── download.rs             Prefetch paralelo, firmas y metadata
│   ├── sync.rs                 Sync de bases (+ workers paralelos)
│   ├── bootstrap.rs            Bootstrap de un root vacío (y sus tests)
│   ├── build.rs                `xpm build` vía xpm-makepkg
│   ├── install/
│   │   ├── mod.rs              Entrada de `xpm install` + InstallPlan
│   │   ├── plan.rs             Archivos locales, resolución y --print
│   │   └── execute.rs          Prefetch, verificación, transacción y registro
│   ├── remove.rs               `xpm remove`
│   ├── upgrade/
│   │   ├── mod.rs              Entrada de `xpm upgrade`
│   │   ├── plan.rs             Plan de reemplazos/upgrades y reporte
│   │   └── execute.rs          Descarga, verificación, transacción y registro
│   ├── query.rs                query / search / info / files
│   ├── file_db.rs              `xpm file-db`
│   ├── check.rs                `xpm check` (-Qk/-Qkk)
│   ├── history.rs              history / diff / rollback
│   ├── repo.rs                 repo / groups / list / clean / import-pacman
│   ├── misc.rs                 mark / deptest
│   └── help/
│       ├── mod.rs              Entrada de ayuda
│       ├── topics.rs           overview, lista de comandos, config y repos
│       └── command/            Ayuda larga por comando
│           ├── mod.rs          Dispatcher
│           ├── sync.rs         sync/install/remove/upgrade
│           ├── query.rs        query/check/mark/deptest
│           ├── inspect.rs      search/info/files
│           └── repo.rs         repo/history/rollback/diff
└── pacman_compat/
    ├── mod.rs                  Entrada argv, detección nativa y try_rewrite
    ├── flags.rs                Modelos Flags/Bundle y parsing de opciones largas
    ├── rewrite.rs              Orquestación de try_rewrite
    ├── build/                  Traducción de operaciones pacman -> xpm
    │   ├── mod.rs              dispatch de build_command
    │   ├── sync.rs             `-S`
    │   ├── query.rs            `-Q`
    │   ├── remove.rs           `-R`
    │   ├── install.rs          `-U`
    │   ├── files_db.rs         `-F`
    │   ├── mark.rs             `-D`
    │   └── deptest.rs          `-T`
    └── tests.rs                Tests de traducción de argv
```

Límites clave:

- `main.rs` solo conecta el proceso y llama a `app::*` + `commands::dispatch`.
- Cada módulo de comando posee la interacción y la orquestación; la lógica
  reutilizable de bases y transacciones vive en `commands/installed.rs` y
  `commands/transaction.rs`.
- `pacman_compat` es traducción pura de argv. Nunca toca el filesystem.

## `crates/xpm-core` — motor

```
src/
├── lib.rs                      Lista pública de módulos y re-exports
├── shell.rs                    Shell quoting compartido por scriptlets/hooks
├── config/                     Configuración TOML
│   ├── mod.rs                  Defaults y re-exports
│   ├── types.rs                SigLevel / Repository / GeneralOptions / XpmConfig
│   ├── load.rs                 Carga, validación y overrides del CLI
│   ├── pacman.rs               pacman.conf -> XpmConfig
│   └── tests.rs                Tests de configuración
├── error.rs                    XpmError / ConfigError
├── check/                      Verificación de archivos instalados (-Qk/-Qkk)
│   ├── mod.rs                  Normalización y re-exports
│   ├── package.rs              PackageCheck y check_package
│   ├── manifest.rs             Comprobaciones rápidas y reparación de manifiestos
│   ├── mtree.rs                Verificación completa de .MTREE
│   └── tests.rs                Tests de check
├── local_db/                   Archivos de la base local por paquete
│   ├── mod.rs                  Constantes, IO de listas y re-exports
│   ├── mtree.rs                Conversión de rutas/hashes de .MTREE
│   ├── backup.rs               Listas backup y .MTREE almacenado
│   ├── files.rs                IO del manifiesto `files`
│   ├── meta.rs                 Origin, versión, changelog, deps/provides/groups
│   ├── record.rs               Registros de metadata staged/atómicos
│   └── tests.rs                Tests de DB local
├── repo_db/                    Parsing de bases sync/.files
│   ├── mod.rs                  Re-exports
│   ├── types.rs                RepoEntry / SyncDb / LocalDb
│   ├── parse.rs                Parsing de archivos y secciones ALPM
│   ├── sync_db.rs              Parsing de .db y caché JSON
│   ├── files_db.rs             Merge de .files
│   ├── query.rs                Matching de búsquedas
│   └── tests.rs                Tests de repo DB
├── package/                    Lectores y metadata de .xp / .pkg.tar.zst
│   ├── mod.rs, pkginfo.rs, buildinfo.rs, mtree.rs,
│   ├── types.rs, validate.rs,
│   └── reader/                 Lector de archivos de paquete
│       ├── mod.rs              Re-exports
│       ├── compression.rs      Detección de compresión y apertura
│       ├── raw.rs              Entradas de metadata crudas
│       ├── metadata.rs         PackageMetadata / read_metadata
│       ├── files.rs            Listados de archivos
│       ├── extract.rs          Extracción de payload
│       └── tests.rs            Tests del lector
├── hooks/                      Hooks de transacción (ciclo de filesystem)
│   ├── mod.rs                  Hook trait (prepare/run), HookContext, ScriptletMode, HookChain
│   ├── extraction/             Extracción y manejo de archivos de config
│   │   ├── mod.rs              FileExtractionHook
│   │   ├── backup.rs           .pacnew/.pacsave y limpieza de archivos stale
│   │   └── mtree.rs            Mapas de hashes MTREE instalados/empaquetados
│   ├── fsutil.rs               Apertura de archivos, attrs, rutas y hashes
│   ├── scriptlet.rs            Pre/PostScriptletHook, shims e integración de shell
│   ├── local_db.rs             LocalDbHook
│   ├── removal.rs              FileRemovalHook y poda de directorios vacíos
│   ├── metadata.rs             MetadataLoadHook
│   └── tests.rs                Tests de hooks
├── transaction/                Motor plan -> prepare -> commit
│   ├── mod.rs                  Transaction, constructores, setters y Drop
│   ├── lock.rs                 FileLock
│   ├── op.rs                   TransactionOp / TransactionState
│   ├── plan.rs                 add_install/add_upgrade/add_remove
│   ├── prepare.rs              Validación previa y permisos
│   ├── commit.rs               Commit, lote paralelo y escritura de versión
│   ├── execute.rs              Ejecución por operación
│   ├── fast_install.rs         Extracción paralela de installs/upgrades seguros
│   ├── accessors.rs            Logging y accessors de estado
│   └── tests.rs                Tests unitarios/e2e de transacción
├── alpm_hooks/                 Compatibilidad con `.hook` de pacman
│   ├── mod.rs                  Constantes y re-exports
│   ├── types.rs                HookWhen/Trigger/AlpmHook y matching
│   ├── parse.rs                Parsing de .hook y descubrimiento de directorios
│   ├── exec.rs                 Ejecución, chroot y shim de consultas pacman
│   ├── query.rs                Globs y conjuntos de nombres instalados
│   └── tests.rs                Tests de hooks
├── pacman_conf/                Lector de pacman.conf
│   ├── mod.rs                  Errores/valores compartidos y re-exports
│   ├── types.rs                Usage, SigLevel*, PacmanRepo/Options/Config
│   ├── builders.rs             Builders de repos y opciones
│   ├── parser/                 Parser orientado a líneas
│   │   ├── mod.rs              Entrada, bucle de archivo y secciones
│   │   ├── directives.rs       Handlers de [options]
│   │   └── repo.rs             Handlers de repositorios e Include
│   ├── include.rs              Expansión de Include con globs
│   ├── siglevel.rs             Parsers de SigLevel/Usage/ParallelDownloads
│   └── tests.rs                Tests del parser
├── resolver/                   Resolución de dependencias SAT
│   ├── mod.rs                  Re-exports y candidatos assume-installed
│   ├── version.rs              vercmp de ALPM
│   ├── dependency.rs           Parsing/matching de DepConstraint
│   ├── types.rs                PackageCandidate / PackagePool
│   ├── provider.rs             Puente DependencyProvider de resolvo
│   ├── plan/                   Construcción de plan de alto nivel
│   │   ├── mod.rs              Requirement y re-exports
│   │   ├── closure.rs          Cierre y orden de dependencias
│   │   ├── conflicts.rs        Comprobación de conflictos solución/instalados
│   │   ├── sat.rs              Helpers de interning del pool
│   │   └── tests.rs            Tests del resolver
│   └── tests.rs                Tests cruzados del resolver
├── depcheck/                   Comprobaciones de remove/install
│   ├── mod.rs                  InstalledPkg / RemoveOptions y re-exports
│   ├── removal/                Planificación y orden de -R
│   │   ├── mod.rs              Entrada de plan, sets y satisfies
│   │   ├── recursive.rs        Descubrimiento de dependencias inversas
│   │   └── order.rs            Orden de dependencias
│   ├── install.rs              InstallTarget, check_install y cierres
│   ├── install_checks.rs       Tests de comprobaciones de install
│   └── tests.rs                Tests de remove
├── conflict/                   Detección de conflictos de archivos
│   ├── mod.rs                  Tipos públicos y checks
│   ├── types.rs                InstalledManifest/TargetManifest/ConflictKind
│   ├── overwrite.rs            Parsing/matching de --overwrite
│   ├── normalize.rs            Normalización/orden de rutas
│   ├── owner.rs                Índice de propiedad y directorios
│   ├── check.rs                Escaneos de conflicto target/filesystem
│   └── tests.rs                Tests de conflictos
├── repo_sync/                  Operaciones remotas de repositorio
│   ├── mod.rs                  RepoSyncResult, expand_repo_url
│   ├── db.rs                   Sync de bases/archivos
│   ├── verify.rs               Firmas y SHA-256
│   ├── download.rs             URLs candidatas y bucle de reintentos
│   ├── transfer.rs             Transferencia HTTP/file y escrituras atómicas
│   ├── progress.rs             Progreso de descarga de una línea
│   └── tests.rs                Tests de sync/descarga
├── query/                      Helpers de consulta compatibles con pacman
│   ├── mod.rs                  Re-exports
│   ├── local.rs                LocalPackage y carga
│   ├── owners.rs               Búsqueda -Qo y normalización de rutas
│   ├── filters.rs              Filtros -Qm/-Qt
│   └── tests.rs                Tests de consultas
├── journal/                    Journal de transacciones
│   ├── mod.rs                  Esquema y re-exports
│   ├── entry.rs                JournalPackage
│   ├── store.rs                Registros y persistencia del journal
│   ├── recovery.rs             Reconciliación de journals interrumpidos
│   ├── time.rs                 Helpers epoch / ISO-8601
│   └── tests.rs                Tests del journal
├── replace/                    Planificación de replaces de sysupgrade
│   ├── mod.rs                  Re-exports
│   ├── patterns.rs             Patrones IgnorePkg/IgnoreGroup
│   ├── resolution.rs           Selección de reemplazos
│   └── tests.rs                Tests de reemplazos
├── cache.rs, deptest.rs, generations.rs, groups.rs, install_reason.rs,
├── migrate.rs, orphans.rs, repo.rs, rollback.rs, signing.rs, txhooks.rs
```

## `crates/xpm-makepkg` — builds limpios desde fuentes

```
src/
├── lib.rs                      Opciones de build, artefactos y entrada
├── pacman-shim.sh              Shim de consultas usado dentro del chroot
└── chroot/
    ├── mod.rs                  Orquestación de build_chroot
    ├── template.rs             Plantilla base-devel compartida, lock y stamp
    ├── clone.rs                Snapshot / reflink / overlay / copy
    ├── prepare.rs              Usuario de build, helpers y keyring del host
    ├── mounts.rs               Bind mounts y mountpoints
    ├── run.rs                  Invocación de makepkg y recogida de artefactos
    ├── cleanup.rs              WorkGuard y limpieza de roots stale
    ├── util.rs                 root_command, ids, fechas y quoting
    └── tests.rs                Tests de chroot
```

## `crates/xpm-progress`

```
src/
├── lib.rs                      Re-exports
├── render.rs                   Porcentaje, layout de barra y líneas
├── settings.rs                 Ajustes globales de enable/tty/verbose
├── parallel.rs                 Progreso agregado de descargas concurrentes
├── operation.rs                Barra de conteo por operación
├── phase.rs                    Barras por fase
└── tests.rs                    Tests de progreso
```

Es intencionadamente ligero en dependencias (`xpm-core` lo importa como
`xpm_core::progress`).

---

## ¿Dónde encuentro…?

| Tarea | Empieza en |
|-------|------------|
| Añadir o renombrar una flag CLI | `crates/xpm/src/cli/args/`, después el módulo del comando |
| Cambiar cómo se traduce una flag pacman | `crates/xpm/src/pacman_compat/flags.rs` y `build/` |
| Cambiar la planificación/orden de instalación | `crates/xpm/src/commands/install/`, `commands/installed.rs` |
| Cambiar extracción, `.pacnew`/`.pacsave` | `crates/xpm-core/src/hooks/extraction/`, `fsutil.rs` |
| Cambiar ejecución de `.INSTALL` | `crates/xpm-core/src/hooks/scriptlet.rs` |
| Cambiar commit/rollback | `crates/xpm-core/src/transaction/` |
| Cambiar compatibilidad de `.hook` pacman | `crates/xpm-core/src/alpm_hooks/` |
| Cambiar parsing de `pacman.conf` | `crates/xpm-core/src/pacman_conf/` |
| Cambiar resolución de dependencias | `crates/xpm-core/src/resolver/plan/` |
| Cambiar carga/validación de configuración | `crates/xpm-core/src/config/` |
| Cambiar parsing de sync `.db`/`.files` | `crates/xpm-core/src/repo_db/` |
| Cambiar archivos de la base local | `crates/xpm-core/src/local_db/` |
| Cambiar comprobaciones de archivos instalados | `crates/xpm-core/src/check/` |
| Cambiar consultas owner/foreign/unrequired | `crates/xpm-core/src/query/` |
| Cambiar el journal de transacciones | `crates/xpm-core/src/journal/` |
| Cambiar replaces de sysupgrade | `crates/xpm-core/src/replace/` |
| Cambiar comprobaciones de remove/install | `crates/xpm-core/src/depcheck/` |
| Cambiar conflictos de archivos | `crates/xpm-core/src/conflict/` |
| Cambiar sync/descarga de repositorios | `crates/xpm-core/src/repo_sync/` |
| Cambiar plantilla o mounts del chroot | `crates/xpm-makepkg/src/chroot/` |
| Añadir un test unitario | El `tests.rs` (o `tests/`) junto al módulo |

## Duplicación conocida (aplazada)

Las siguientes duplicaciones son conocidas y se dejan a propósito; unificarlas
es un cambio dedicado con sus propios tests, no una división mecánica:

- Los abridores de archivo/compresión existen en
  `package/reader/compression.rs`, `repo_db/parse.rs` y `hooks/fsutil.rs`.
- `sha256_file` existe en `check/mtree.rs`, `hooks/fsutil.rs` y
  `package/validate.rs`.
- Los lectores de la base local en `crates/xpm/src/commands/installed.rs` se
  solapan con `xpm-core::local_db` / `xpm-core::query`.
- `install` y `upgrade` comparten el flujo descarga → verificación → hooks →
  commit; ver `commands/transaction.rs` antes de tocar cualquiera.

## Tests

- Los tests unitarios viven junto al módulo como `tests.rs` (o `tests/`).
- Los tests de integración viven en `crates/xpm/tests/`. Los suites de un solo
  archivo quedan como `*.rs` (`cli_repo_journey.rs`, `cli_local_package.rs`,
  `cli_help.rs`); los suites agrupados usan `<name>/main.rs` más módulos de
  funcionalidad, manteniendo estable el target y el fixture compartido:
  - `cli_journey/{rollback,hooks,diff_history}.rs`
  - `cli_pacman_compat_flags/{sync_query,files_cache,upgrade}.rs`
  - `cli_query_repair/{query,check,mark}.rs`

## Convenciones

- Los helpers cruzados son `pub(super)`; la superficie pública se re-exporta
  desde el root del módulo (`mod.rs`), así
  `xpm_core::hooks::FileExtractionHook` y `xpm_core::transaction::FileLock`
  siguen funcionando.
- Los roots de módulo (`mod.rs`) solo contienen tipos, re-exports, imports
  compartidos y la función de orquestación. Deben mantenerse pequeños.
- Los tests usan `use super::*` y permanecen en el módulo que prueban; mover un
  cuerpo de test a `tests.rs` no cambia su ruta ni visibilidad.
- Ejecutar `cargo fmt --all --check`,
  `cargo clippy --all-targets -- -D warnings` y `cargo test --workspace` antes
  de publicar cambios.
