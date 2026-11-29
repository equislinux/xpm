# Destinos de fetch — Repositorios, mirrors y endpoints de sync

Este documento define la estructura de repositorios, la configuración de
mirrors y los endpoints de sincronización usados por xpm.

---

## Resumen

xpm descarga paquetes y bases de datos desde repositorios configurados. Cada
repositorio puede tener varios mirrors por redundancia y rendimiento.

```
Repositorio
├── Archivos de base de datos (.db, .files)
└── Archivos de paquete (.xp o .pkg.tar.zst)
```

---

## Formato de URL y variables

Las URLs de repositorio soportan sustitución de variables para construir rutas
dinámicas.

### Variables soportadas

| Variable | Descripción | Ejemplo |
|----------|-------------|---------|
| `$repo` | Nombre del repositorio | `core`, `extra`, `x-repo` |
| `$arch` | Arquitectura del sistema | `x86_64`, `aarch64` |

### Ejemplos de URL

```
# Mirror estándar de Arch Linux
https://mirror.rackspace.com/archlinux/$repo/os/$arch

# Repositorio en GitHub Pages
https://equislinux.github.io/x-repo/$arch

# Mirror local
file:///srv/repo/$repo/$arch

# CDN personalizado
https://cdn.example.com/packages/$repo/os/$arch
```

---

## Repositorios predefinidos

Estos repositorios vienen integrados en xpm y se configuran en `/etc/xpm.conf`.

### Default de la distribución X

| Repositorio | Descripción | Prioridad |
|-------------|-------------|-----------|
| `x-repo` | Paquetes de la distribución X | 1 (máxima) |
| `core` | Sistema base de Arch Linux | 2 |
| `extra` | Paquetes extra de Arch Linux | 3 |

### Configuración por defecto

```toml
# /etc/xpm.conf

[[repo]]
name = "x-repo"
server = ["https://equislinux.github.io/x-repo/$arch"]
sig_level = "optional"

[[repo]]
name = "core"
server = [
    "https://mirror.rackspace.com/archlinux/$repo/os/$arch",
    "https://mirrors.kernel.org/archlinux/$repo/os/$arch"
]

[[repo]]
name = "extra"
server = [
    "https://mirror.rackspace.com/archlinux/$repo/os/$arch",
    "https://mirrors.kernel.org/archlinux/$repo/os/$arch"
]
```

---

## Endpoints de sync

### Archivos de base de datos

Cada repositorio ofrece estos archivos:

| Archivo | Descripción | Obligatorio |
|---------|-------------|-------------|
| `<repo>.db` | Base de metadata de paquetes | Sí |
| `<repo>.db.sig` | Firma de la base | Si `sig_level != never` |
| `<repo>.files` | Base de listado de archivos | Opcional |
| `<repo>.files.sig` | Firma de la base de archivos | Opcional |

### Construcción de la URL de sync

```
Base URL:     https://mirror.example.com/archlinux/$repo/os/$arch
Base de datos: https://mirror.example.com/archlinux/core/os/x86_64/core.db
Firma:        https://mirror.example.com/archlinux/core/os/x86_64/core.db.sig
Files DB:     https://mirror.example.com/archlinux/core/os/x86_64/core.files
```

### URLs de descarga de paquetes

```
Base URL:     https://mirror.example.com/archlinux/$repo/os/$arch
Paquete:      https://mirror.example.com/archlinux/core/os/x86_64/linux-6.7.1-1-x86_64.pkg.tar.zst
Firma:        https://mirror.example.com/archlinux/core/os/x86_64/linux-6.7.1-1-x86_64.pkg.tar.zst.sig
```

---

## Backend GitHub Pages

xpm soporta repositorios alojados en GitHub Pages para distribución sencilla.

### Estructura del repositorio

```
x-repo/
├── x86_64/
│   ├── x-repo.db
│   ├── x-repo.db.sig
│   ├── x-repo.files
│   ├── package-1.0.0-1-x86_64.xp
│   ├── package-1.0.0-1-x86_64.xp.sig
│   └── ...
└── aarch64/
    ├── x-repo.db
    └── ...
```

### Formato de URL de GitHub Pages

```
https://<owner>.github.io/<repo>/$arch/<db-o-paquete>
```

### Añadir un repositorio de GitHub Pages

```bash
xpm repo add my-repo https://username.github.io/my-repo/$arch
```

---

## Selección de mirror

### Orden de prioridad

1. Repositorios añadidos por el usuario (`/etc/xpm.d/*.toml`)
2. Repositorios predefinidos (orden de configuración)
3. Dentro del repositorio: primer mirror disponible

### Comportamiento de fallback

```
Mirror 1 (primario)
    ↓ timeout/error
Mirror 2 (fallback)
    ↓ timeout/error
Mirror N
    ↓ todos fallan
Error: repositorio inalcanzable
```

### Futuro: selección inteligente de mirrors

> **Planificado para la fase 9** — ranking automático de mirrors basado en:
> - proximidad geográfica
> - medición de latencia
> - test de ancho de banda
> - estado de sync del mirror

---

## Repositorios añadidos por el usuario

Los usuarios pueden añadir repositorios temporales almacenados en `/etc/xpm.d/`.

### Añadir un repositorio

```bash
xpm repo add chaotic-aur https://cdn-mirror.chaotic.cx/$repo/$arch
```

Crea `/etc/xpm.d/chaotic-aur.toml`:

```toml
name = "chaotic-aur"
server = ["https://cdn-mirror.chaotic.cx/$repo/$arch"]
```

### Listar repositorios

```bash
xpm repo list
```

Salida:
```
:: Active repositories:

   [predefined]
   x-repo (1 server(s), sig: optional)
   core (2 server(s), sig: optional)
   extra (2 server(s), sig: optional)

   [user-added]
   chaotic-aur (1 server(s), sig: optional)
```

### Eliminar un repositorio

```bash
xpm repo remove chaotic-aur
```

---

## Niveles de verificación de firma

| Nivel | Descripción |
|-------|-------------|
| `required` | Las firmas deben existir y ser válidas |
| `optional` | Se comprueban si existen; se permite sin firma |
| `never` | Omite la verificación de firma |

### Override por repositorio

```toml
[[repo]]
name = "trusted-repo"
server = ["https://trusted.example.com/$repo/$arch"]
sig_level = "required"

[[repo]]
name = "local-testing"
server = ["file:///home/user/packages/$arch"]
sig_level = "never"
```

---

## Configuración de red

### Timeouts

| Operación | Default | Clave de configuración |
|-----------|---------|------------------------|
| Conexión | 10s | `connect_timeout` |
| Descarga | 300s | `download_timeout` |

### Descargas en paralelo

```toml
[options]
parallel_downloads = 10   # Default: 10 descargas concurrentes
```

### Sync condicional y `.files`

La metadata del repositorio usa `ETag`/`If-Modified-Since`; un `304` solo se
acepta si el `.db`/`.files` local coincide con el SHA-256 guardado al verificar.
Los validadores quedan asociados al mirror que los emitió, así que cambiar de
mirror fuerza una descarga completa.

`.db` y `.files` se descargan en paralelo desde el mismo mirror. Un `.db` nuevo
marca `.files` como stale: `upgrade` omite `.files` en su sync interno,
`xpm sync` lo refresca y `xpm file-db` lo refresca automáticamente antes de
responder. `xpm sync --force` ignora los validadores y descarga ambos.

### Soporte de proxy

```bash
# Variables de entorno
export http_proxy="http://proxy:8080"
export https_proxy="http://proxy:8080"
```

---

## Modo offline

Para sistemas air-gapped, usa repositorios locales de archivos:

```toml
[[repo]]
name = "offline-core"
server = ["file:///mnt/packages/core/$arch"]
sig_level = "never"
```

### Crear un mirror local

```bash
# Sincronizar un mirror local
rsync -avz rsync://mirror.example.com/archlinux/core/os/x86_64/ \
    /mnt/packages/core/x86_64/
```

---

## Ver también

- [Referencia CLI](cli.md)
- [Configuración de ejemplo](../../etc/xpm.conf.example)
- [ROADMAP fase 5](../../ROADMAP.md) — implementación de bases de repositorio
