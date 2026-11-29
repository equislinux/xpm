# xpm — Arquitectura

Arquitectura técnica de `xpm`, basada en el layout del workspace, el código de las crates bajo
`crates/`, el README y los documentos de esta carpeta.

---

## Workspace y crates

El repositorio es un Cargo workspace con cuatro miembros:

```
xpm/
├── Cargo.toml                  # raíz del workspace (resolver 2, deps compartidas, versión 0.1.1)
├── crates/
│   ├── xpm/                    # crate binaria — frontend CLI
│   │   └── src/
│   │       ├── main.rs         # entry point: SIGPIPE, clap, logging, dispatch
│   │       ├── cli/            # definiciones CLI con clap (comandos, aliases, flags)
│   │       ├── app/            # descubrimiento de config/overrides y tracing
│   │       ├── commands/       # un módulo por familia de comandos
│   │       └── pacman_compat/  # traducción de argv estilo pacman
│   ├── xpm-core/               # crate librería — lógica core
│   │   └── src/
│   │       ├── lib.rs          # raíz de módulos y re-exports
│   │       ├── hooks/          # hooks de transacción (extracción, scriptlets, removal)
│   │       ├── transaction/    # motor plan / prepare / commit
│   │       ├── alpm_hooks/     # compatibilidad con .hook de pacman
│   │       ├── pacman_conf/    # lector de pacman.conf
│   │       ├── resolver/       # resolución SAT (resolver/plan/)
│   │       ├── depcheck/       # comprobaciones de install/remove
│   │       ├── conflict/       # detección de conflictos de archivos
│   │       ├── repo_sync/      # sync remoto de bases y paquetes
│   │       ├── repo_db/        # parseo de .db / .files
│   │       ├── local_db/       # archivos de la base local por paquete
│   │       ├── config/         # configuración TOML
│   │       ├── check/          # verificación de archivos instalados
│   │       ├── query/          # consultas owner/foreign/unrequired
│   │       ├── journal/        # journal de transacciones
│   │       ├── replace/        # replaces de sysupgrade
│   │       ├── package/        # lectores/parsers .xp / .pkg.tar.zst
│   │       └── error.rs, repo.rs, signing.rs, ...
│   ├── xpm-makepkg/            # orquestación de builds limpios (chroot/)
│   └── xpm-progress/           # renderizado de progreso
├── etc/xpm.conf.example        # configuración de ejemplo
├── tests/                      # tests de integración de bases de repositorio
├── ROADMAP.md                  # roadmap de desarrollo interno
└── docs/                       # documentación (esta carpeta)
```

La crate binaria (`xpm`) depende de `clap`, `anyhow`, `tracing`, `tracing-subscriber`,
`xpm-core` y `xpm-makepkg`. Toda la lógica de dominio vive en `xpm-core`; `main.rs` solo
conecta el proceso.

Ver [`module-map.md`](module-map.md) para el índice por archivo y la tabla
"dónde encuentro…".

## Flujo de despacho del CLI

`main.rs` sigue un pipeline lineal:

1. Parseo del CLI con clap (`Cli::parse`).
2. Inicialización del logging con `tracing`; la verbosidad `-v`/`-vv`/`-vvv` se asigna a
   INFO/DEBUG/TRACE (por defecto WARN). `RUST_LOG` lo sobrescribe vía `EnvFilter`.
3. Carga de la configuración desde `--config` o `--sysroot`; si el archivo falta, el parser
   cae a los defaults integrados (`load_or_default`).
4. Aplicación de overrides del CLI para `--root`, `--sysroot`, `--dbpath`, `--cachedir`,
   `--no-color`, `--no-alpm-hooks`, integración de shell y `--scriptlets`.
5. Despacho al handler del subcomando parseado.

## Resolución de dependencias

El resolver vive en `crates/xpm-core/src/resolver/` y delega toda la mecánica SAT a la crate
`resolvo` (CDCL, watched literals, unit propagation). xpm aporta el modelo de datos y la
implementación de `DependencyProvider`. Cuatro módulos:

| Módulo | Archivo | Propósito |
|--------|---------|-----------|
| `version` | `version.rs` | Parsing/comparación de versiones compatible con `vercmp` de ALPM |
| `dependency` | `dependency.rs` | Parsing y matching de constraints de dependencia |
| `types` | `types.rs` | Package pool y puente de interning hacia resolvo |
| `provider` | `provider.rs` | `XpmProvider` implementando `Interner` + `DependencyProvider` de resolvo |
| `plan/closure` | `plan/closure.rs` | Resolución de requisitos y orden de dependencias |
| `plan/conflicts` | `plan/conflicts.rs` | Conflictos de la solución contra paquetes instalados |
| `plan/sat` | `plan/sat.rs` | Helpers de interning del pool para las constraints del solver |

Tipos clave:

- `Version` — versión ALPM parseada `[epoch:]pkgver[-pkgrel]`; comparación segmento a segmento
  (numérico vs. alfabético) acorde a `vercmp`.
- `Operator` — `Ge (>=)`, `Le (<=)`, `Gt (>)`, `Lt (<)`, `Eq (=)`.
- `DepConstraint` — una dependencia parseada como `glibc>=2.38` (`name`, `op` opcional,
  `version` opcional); `matches(&Version)` evalúa un candidato.
- `PackageCandidate` — una versión instalable con `name`, `version`, `depends`, `conflicts`,
  `provides`, `optdepends`.
- `PackagePool` — arena de interning que asigna nombres, candidatos, version sets, uniones de
  version sets y strings a los IDs opacos de resolvo. Los conflictos usan
  `intern_conflict_version_set`, que guarda el constraint con `negated = true` para que resolvo
  prohíba a los candidatos que *sí* matchean.
- `XpmProvider` — alimenta el pool al solver (`filter_candidates`, `get_candidates`,
  `sort_candidates` de mayor a menor, `get_dependencies` asignando `depends` a requirements y
  `conflicts` a constrains).

El modelo del resolver se expresa como cláusulas CNF:

| Requisito | Cláusula CNF | Significado |
|-----------|--------------|-------------|
| Dependencia | `!foo OR bar` | Si `foo` está instalado, `bar` debe estarlo también |
| Requisito raíz | `foo` | El paquete objetivo es obligatorio |
| Conflicto | `!bar_v1 OR !bar_v2` | Versiones mutuamente excluyentes |

El CLI usa el resolver: `commands/install` construye los `PackageCandidate` desde las bases de
sync y llama a `resolve_closure_with_installed`, mientras que `commands/upgrade` construye el plan
desde `read_latest_remote_entries`/`Version::cmp_versions` y resuelve los reemplazos con
`resolve_closure`. Los detalles de librería y cobertura de tests están en [`resolver.md`](resolver.md).

## Formato de paquete

xpm lee paquetes `.xp` de forma nativa y mantiene compatibilidad con los `.pkg.tar.zst` de Arch.
Ambos son archivos `tar.zst` (compresión zstd; el lector también autodetecta gzip y xz por magic
bytes) que contienen entradas de metadatos:

| Entrada | Contenido |
|---------|-----------|
| `.PKGINFO` | Metadatos `key = value`: nombre, versión+release, descripción, URL, fecha de build, tamaño, arch, licencias, `depends`, `makedepends`, `checkdepends`, `optdepends`, `provides`, `conflicts`, `replaces` |
| `.BUILDINFO` | Registro del entorno de build reproducible |
| `.MTREE` | Manifest de archivos con modos, tamaños y hashes SHA-256 (`sha256digest=`) |
| `.INSTALL` | Scriptlets bash opcionales (`pre_install`, `post_install`, `pre_upgrade`, `post_upgrade`, `pre_remove`, `post_remove`) |

`crates/xpm-core/src/package/reader.rs` ofrece `read_metadata`, `list_files`, `extract_to` y
`read_raw_entry`; los parsers viven en `pkginfo.rs`, `buildinfo.rs` y `mtree.rs`; los structs
compartidos en `types.rs`. `validate.rs` implementa la validación de integridad
post-extracción: los archivos extraídos se comprueban contra el manifest `.MTREE` en checksums
SHA-256, tamaños y tipos de archivo.

## Base de datos de repositorio y sync

`repo_db.rs` parsea las bases de datos de repositorio estilo ALPM:

- `RepoEntry` — un paquete con metadatos más las extensiones opcionales de xpkg: `filename`,
  `sha256sum`, `url` y una lista `files`.
- `SyncDb` / `LocalDb` — base de datos de sync parseada y la base de datos local de instalados.
- `parse_sync_db`, `merge_files_db` — parsean el archivo `.db` y fusionan la lista `.files`
  opcional.

`repo_sync/` maneja las operaciones remotas:

- `expand_repo_url` — sustituye `$repo` y `$arch` en las URLs de mirrors.
- `sync_repo_databases` — descarga `<repo>.db` (obligatorio) y `<repo>.files` (best-effort)
  en paralelo desde el mismo mirror, probando los mirrors en orden con reintentos.
- El sync HTTP envía validadores `ETag`/`If-Modified-Since`. Un `304` solo se acepta si el
  archivo local coincide con el SHA-256 guardado al verificarlo, y los validadores quedan
  asociados al mirror que los emitió.
- Un `.db` nuevo marca `.files` como stale; `upgrade` omite `.files` en su sync interno y
  `file-db` lo refresca automáticamente. `--force` ignora los validadores.
- `verify_remote_signature` / `verify_sha256` — enforcement de firma y checksum.
- `package_download_candidates` / `download_first_available` — construyen URLs candidatas para
  un paquete y descargan desde el primer mirror alcanzable.

Las bases de datos de sync caen bajo `<db_path>/sync/` (p.ej. `/var/lib/xpm/sync/<repo>.db`). La
base de datos local de paquetes instalados vive bajo `<db_path>/local/<pkg>/` y guarda al
menos un archivo `version` y un manifest `files`. `local_db::record::write_record` escribe la
metadata mediante archivos temporales y renombrados, con `version` al final; los upgrades
preparan el registro antes de reemplazar archivos mediante `LocalDbHook::prepare`.

## Firma

`signing.rs` verifica firmas OpenPGP separadas mediante el binario `gpg` del sistema,
manteniendo como autoridad el keyring de pacman y keyboxd:

- `verify_file` ejecuta `gpg --batch --no-tty --verify <sig> <artifact>` y clasifica el
  resultado como `Good`, `UnknownKey` o `Bad`.
- Se soportan los layouts de keyring de pacman (`pubring.kbx`, `pubring.gpg`,
  `trustedkeys.gpg`); xpm no enlaza una segunda implementación OpenPGP.
- Las verificaciones de paquetes correctas se cachean en `<artifact>.sig.verified`, con el
  SHA-256 del paquete, el SHA-256 de la firma y la identidad del trust store. El hash del
  paquete se reutiliza del prefetch en lugar de recalcularlo.
- `sig_level` y `database_sig_level` controlan `required`/`optional`/`never`, globalmente y
  por repositorio.

## Transacciones y hooks

`transaction/` implementa el motor de transacciones con un ciclo de vida
plan/prepare/commit (`plan.rs`, `prepare.rs`, `commit.rs`, `execute.rs`, `fast_install.rs`,
`lock.rs`, `op.rs`): los installs sin scriptlets se extraen en paralelo; los upgrades
seguros se unen al mismo lote solo con `parallel_upgrade_extract = true` y sin scriptlets
ni backups de configuración.

- `FileLock` — lock de filesystem (bajo la base de datos local) que impide operaciones xpm
  concurrentes.
- `TransactionOp` — `Install { pkg_name, pkg_version, pkg_file, reason, origin }`,
  `Remove { pkg_name }`, `Upgrade { ... }`.
- `TransactionState` — `Planning`, `Prepared`, `Committed`, `RolledBack`.
- `Transaction` — recoge operaciones durante el planning, ejecuta el pre-flight de prepare y
  luego commitea; los fallos disparan lógica de rollback; las operaciones se añaden al log
  (por defecto `/var/log/xpm.log` bajo la raíz).

`hooks/` ofrece el trait `Hook` y un `HookChain` (`extraction/`, `scriptlet.rs`,
`removal.rs`, `local_db.rs`, `metadata.rs`, `fsutil.rs`). `Hook::prepare` permite preparar
estado antes de tocar archivos; `LocalDbHook` lo usa para staged del registro en upgrades y
lo publica tras la extracción, con `version` al final. La cadena por defecto ejecuta, por
operación:

1. `MetadataLoadHook` — valida/carga los metadatos del paquete para la operación.
2. `PreScriptletHook` — ejecuta los pre-scriptlets de `.INSTALL` (`pre_install`, `pre_upgrade`,
   `pre_remove`).
3. `FileExtractionHook` — extrae los archivos del paquete con la propiedad correcta. Los
   archivos de configuración (entradas `backup`) nunca se pisan en silencio: si el archivo
   existente difiere se conserva y la versión nueva se escribe como `<file>.pacnew`; en
   upgrades, los archivos que la versión nueva ya no trae se eliminan, preservando los configs
   modificados como `<file>.pacsave`. El `.MTREE` crudo de cada instalación (gzip o plano) queda
   guardado en la base local para la siguiente comparación.
4. `FileRemovalHook` — elimina los archivos trackeados al desinstalar (y poda directorios vacíos
   fuera de la raíz del sistema); los `backup` modificados pasan a `.pacsave` salvo `--nosave`.
5. `PostScriptletHook` — ejecuta los post-scriptlets de `.INSTALL` (`post_install`,
   `post_upgrade`, `post_remove`).
6. `LocalDbHook` — registra/elimina el paquete en la base de datos local. En upgrades el
   registro se prepara antes de reemplazar archivos y se publica tras la extracción; `version`
   se escribe al final, así un lector que ve la versión nueva también ve la metadata
   correspondiente. En installs el registro se escribe en este punto.

Los scriptlets se ejecutan con `/bin/sh` y las variables `XPM_ROOT_DIR`, `XPM_PKG_NAME` y
`XPM_PKG_VERSION`. `--scriptlets skip` evita la ejecución; `require` convierte fallos en
errores de transacción. La extracción paralela desactiva la poda de directorios vacíos para
evitar carreras entre workers.

Alrededor de la transacción, `alpm_hooks/` ejecuta los `.hook` estilo pacman
(`/usr/share/libalpm/hooks`, `/etc/pacman.d/hooks`, override con
`XPM_ALPM_HOOKS_DIRS`): triggers `Operation`/`Type=Package` con globs, `Depends`,
`AbortOnFail` y `NeedsTargets`; un pre-hook fallido aborta cuando está marcado. Los
hooks que consultan paquetes instalados con `pacman -Q...` (por ejemplo mkinitcpio) se
ejecutan con un shim temporal de consulta respaldado por la base de datos de xpm; xpm
nunca escribe la base de datos local de pacman. `import-pacman` es una migración de
solo lectura y en un único sentido.

La integración con generaciones vive en `journal.rs`/`generations.rs`/`rollback.rs`: el journal
enlaza la generación vigente tras los post-hooks, `diff` lee el `packages.tsv` de una generación
y `rollback` invierte un journal exitoso usando la caché de paquetes (`cache.rs`).

`journal/recovery.rs` reconcilia los journals que quedaron en estado `running` por un crash:
al inicio de la siguiente transacción (bajo el lock) repara la metadata de los paquetes cuya
versión instalada ya coincide con la del journal, usando el paquete cacheado y su checksum.
Esos journals se finalizan como `recovered`; si el paquete ya no está en caché se reporta y
se finaliza como `failed` sin tocar los registros existentes.

## Configuración

`/etc/xpm.conf` es un archivo TOML con `[options]` y un bloque `[[repo]]` por repositorio
predefinido. Los defaults provienen de `config.rs` y `etc/xpm.conf.example`:

```toml
[options]
root_dir = "/"
db_path = "/var/lib/xpm/"
cache_dir = "/var/cache/xpm/pkg/"
log_file = "/var/log/xpm.log"
gpg_dir = "/etc/xpm/gnupg/"     # default del código
sig_level = "optional"               # optional | required | never
color = true
parallel_downloads = 10            # default
# parallel_upgrade_extract = false # extracción paralela opt-in de upgrades seguros
check_space = true
alpm_hooks = true                    # false skips pacman-style .hook files
# database_sig_level = "optional"    # fallback a sig_level
# scriptlet_mode = "auto"            # auto | skip | require
# shell_integration = false          # shims en ~/.local/bin para roots no-root
# architecture = "x86_64"            # autodetectado si no se define
# hold_pkg = ["linux"]
# ignore_pkg = [...]
# ignore_group = [...]

[[repo]]
name = "x"
server = ["https://equislinux.github.io/x-repo/x/$arch"]
# sig_level = "required"             # override opcional por repositorio
```

Notas:

- Si el archivo no existe, xpm cae a los defaults integrados (`XpmConfig::default`), cuyo único
  repositorio es `x` en `https://equislinux.github.io/x-repo/x/$arch`.
- El directorio GPG se resuelve con `effective_gpg_dir()`: el `gpg_dir` configurado si existe,
  luego el keyring nativo `/etc/xpm/gnupg`. El keyring de pacman solo se usa si se configura
  explícitamente.
- La validación de config rechaza `parallel_downloads = 0`, nombres de repo vacíos y
  repositorios sin servidores.
- `sig_level` puede definirse globalmente o por repositorio; el valor por repo gana si está
  presente.
- Los repositorios añadidos por el usuario se guardan individualmente en
  `/etc/xpm.d/<name>.toml` y se gestionan con `xpm repo add/remove/list`.
- Las variables de URL `$repo` y `$arch` se sustituyen en el momento del fetch.

## Hosting del repositorio

El repositorio por defecto está en GitHub Pages en `equislinux.github.io/x-repo` y es accesible como
árbol estático; por eso xpm soporta cualquier servidor HTTP estático (la migración a un VPS es
transparente). El orden de los repositorios predefinidos en la config decide la prioridad de
paquetes (gana el primer repositorio que ofrezca el paquete); dentro de un repositorio, los
mirrors se prueban en orden hasta que uno responde.

## Dependencias externas (workspace)

| Área | Crates |
|------|--------|
| CLI | `clap` 4 |
| Serialización | `serde` 1, `serde_json` 1, `toml` 0.8 |
| Errores | `anyhow` 1, `thiserror` 2 |
| Resolución | `resolvo` 0.10 |
| Archivos/compresión | `tar` 0.4, `zstd` 0.13, `flate2` 1, `xz2` 0.1 |
| Cripto/integridad | `sha2` 0.10, `md-5` 0.10; OpenPGP vía `gpg` del sistema |
| Sistema/globbing | `libc` 0.2, `glob` 0.3 |
| Logging | `tracing` 0.1, `tracing-subscriber` 0.3 |
| Red | `reqwest` 0.12 (blocking, rustls-tls) |
| Progreso | `xpm-progress` (workspace) |

Las firmas requieren el binario `gpg` en runtime; xpm no enlaza una librería C de OpenPGP.

## Referencias

- Detalles del resolver y cobertura de tests: [`resolver.md`](resolver.md)
- Objetivos de fetch y endpoints: [`fetch-targets.md`](fetch-targets.md)
- Integración con xpkg: [`integration.md`](integration.md)
- Config de ejemplo: [`../../etc/xpm.conf.example`](../../etc/xpm.conf.example)
