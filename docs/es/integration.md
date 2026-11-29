# Guía de integración: xpm y xpkg

Este documento describe cómo trabajan juntos `xpm` y `xpkg` en el ecosistema X.

## Roles de las herramientas

| Herramienta | Rol | Binario CLI | Configuración |
|-------------|-----|-------------|---------------|
| **xpm** | Gestor de paquetes | `/usr/bin/xpm` | `/etc/xpm.conf` |
| **xpkg** | Constructor de paquetes | `/usr/bin/xpkg` | `~/.config/xpkg/xpkg.conf` |

`xpm` instala, elimina y gestiona paquetes en el sistema destino. `xpkg`
construye esos paquetes desde recetas (XBUILD o PKGBUILD), los valida, los firma
y gestiona las bases de datos de repositorio.

## Ciclo de vida de un paquete

```
Código fuente → receta XBUILD → xpkg build → paquete .xp → xpm install → Sistema
```

1. El desarrollador escribe una receta XBUILD (TOML) o PKGBUILD.
2. `xpkg build` lee la receta, descarga fuentes, compila en un entorno aislado
   (fakeroot), produce un archivo `.xp` (tar.zst) y opcionalmente lo firma con
   OpenPGP.
3. `xpkg repo-add` añade el paquete a una base de datos de repositorio.
4. El repositorio (`.xp` + `.sig` + bases de datos) se sube a un servidor HTTP
   estático.
5. En el sistema destino, `xpm sync` descarga la metadata del repositorio.
6. `xpm install <package>` o `xpm upgrade` descarga el `.xp`, verifica la firma,
   extrae los archivos, ejecuta los scriptlets `.INSTALL` y registra el paquete
   en la base de datos local.

## Formato de paquete compartido

Ambas herramientas usan el formato ALPM-compatible `.xp` (archivo `.tar.zst`):

| Entrada | Generada por xpkg | Usada por xpm | Propósito |
|---------|-------------------|---------------|-----------|
| `.PKGINFO` | Sí | Sí | Nombre, versión, dependencias y metadata |
| `.BUILDINFO` | Sí | Sí | Registro reproducible del entorno de build |
| `.MTREE` | Sí | Sí | Jerarquía de archivos con hashes SHA-256 |
| `.INSTALL` | Sí | Sí | Scriptlets opcionales de install/remove/upgrade |

## Ejecución de scriptlets

Cuando `xpm` procesa un paquete con `.INSTALL`, ejecuta los scriptlets como
funciones de shell:

| Operación | Función | Momento |
|-----------|---------|---------|
| Install | `pre_install` | Antes de extraer archivos |
| Install | `post_install` | Después de extraer y registrar en la base local |
| Upgrade | `pre_upgrade` | Antes de eliminar la versión antigua |
| Upgrade | `post_upgrade` | Después de extraer la versión nueva |
| Remove | `pre_remove` | Antes de eliminar archivos |
| Remove | `post_remove` | Después de eliminar y limpiar la base local |

Los scriptlets reciben:

- `XPM_ROOT_DIR` — directorio raíz de instalación
- `XPM_PKG_NAME` — nombre del paquete
- `XPM_PKG_VERSION` — versión del paquete

## Verificación de firmas

1. `xpkg sign` firma el `.xp` y produce `.xp.sig` (firma OpenPGP separada).
2. La clave pública se distribuye como `trustedkeys.gpg` en el repositorio.
3. `xpm` carga el keyring desde `gpg_dir` (por defecto `/etc/xpm/gnupg/`).
4. Durante `sync` e `install`, `xpm` verifica las firmas contra el keyring.
5. `sig_level` controla el enforcement: `optional` (avisa) y `required` (falla
   ante firma ausente o inválida).

## Base de datos del repositorio

`xpkg repo-add` crea y gestiona bases de datos ALPM (`.db.tar.gz` +
`.files.tar.gz`) con metadata extendida:

| Campo | ALPM estándar | Extensión xpkg |
|-------|---------------|----------------|
| FILENAME | Sí | — |
| SHA256SUM | — | Sí |
| URL | — | Sí (URL de origen para rebuilds) |

`xpm` lee tanto los campos estándar como los extendidos, manteniendo
compatibilidad con repositorios de Arch Linux.

## Resolución de dependencias

`xpkg` declara las dependencias en la receta (`depends`, `makedepends`,
`optdepends`, etc.) y las escribe en `.PKGINFO`.

`xpm` lee esas declaraciones y usa su resolver SAT (`resolvo`) para calcular un
conjunto de instalación válido, gestionando:

- Restricciones de versión (por ejemplo `glibc>=2.35`)
- Conflictos (`conflicts`)
- Proveedores virtuales (`provides`)
- Dependencias opcionales (`optdepends`)
- Dependencias transitivas

## Ejemplos

### Construir e instalar un paquete en local

```bash
# Máquina de desarrollo
xpkg build                 # genera hello-1.0.0-1-x86_64.xp
scp hello-1.0.0-1-x86_64.xp user@target:/tmp

# Máquina destino
sudo xpm install /tmp/hello-1.0.0-1-x86_64.xp
```

### Construir y publicar en un repositorio

```bash
# Máquina de desarrollo
xpkg build
xpkg repo-add /repo/x/x86_64/x.db.tar.gz hello-1.0.0-1-x86_64.xp
# Subir /repo/ al servidor HTTP

# Máquina destino
sudo xpm sync
sudo xpm install hello
```

## Alineación de versiones

Ambas herramientas comparten el formato de paquete y deben actualizarse en
lockstep cuando cambie el formato. La versión del formato es implícita en la
estructura de `.PKGINFO`, no un número de versión explícito.

Consulta el ROADMAP de cada herramienta para los hitos de compatibilidad.
