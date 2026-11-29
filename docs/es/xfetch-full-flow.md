# Ejemplo de flujo completo de instalación: xfetch

Este documento registra un flujo de instalación completo de extremo a extremo
con `xpm` y `xfetch`.

## Objetivo

Validar que `xpm` puede:

1. Sincronizar la metadata del repositorio.
2. Resolver y descargar `xfetch`.
3. Confirmar la transacción y extraer los archivos.
4. Registrar el paquete en la base de datos local.
5. Ejecutar la aplicación instalada.

## Entorno de prueba

El flujo se ejecutó en un entorno aislado (no el root del sistema):

- `root_dir = /tmp/xpm-root`
- `db_path = /tmp/xpm-db`
- `cache_dir = /tmp/xpm-cache`
- configuración personalizada: `/tmp/xpm-local.conf`
- mirror local derivado de x-repo

## Comandos usados

### 1) Sync

```bash
xpm --config /tmp/xpm-local.conf sync
```

Resultado observado:

- repositorio `x` sincronizado correctamente
- la base local parseada reportó `1 package(s) loaded`

### 2) Instalar xfetch

```bash
xpm --config /tmp/xpm-local.conf --no-confirm install xfetch
```

Resultado observado:

- paquete descargado a `/tmp/xpm-cache/xfetch-0.1.0-1-x86_64.xp`
- transacción preparada y confirmada
- salida con `1 package(s) installed successfully`

## Verificación posterior

### A) Binario extraído

Se verificó que el archivo existe y es ejecutable:

- `/tmp/xpm-root/usr/bin/xfetch`

### B) Entrada en la base local

Se verificó el archivo de versión:

- `/tmp/xpm-db/local/xfetch/version`
- contenido: `0.1.0-1`

### C) La aplicación arranca

Ejecutado:

```bash
/tmp/xpm-root/usr/bin/xfetch
```

Resultado:

- la aplicación arrancó correctamente e imprimió información del sistema

### D) Shim de línea de comandos (bash/zsh)

Para la instalación aislada no-root, `xpm` creó un shim:

- `~/.local/bin/xfetch -> /tmp/xpm-root/usr/bin/xfetch`

Comprobaciones interactivas:

- `zsh -ic 'command -v xfetch'` devolvió `~/.local/bin/xfetch`
- `bash -ic 'command -v xfetch'` devolvió `~/.local/bin/xfetch`

## Conclusión

El flujo de instalación funciona de extremo a extremo para este escenario:
sync → descarga → prepare → commit → extracción → registro local → binario
ejecutable.
