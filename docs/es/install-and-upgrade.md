# Instalar y actualizar paquetes con xpm

Esta guía breve explica el flujo estándar para instalar paquetes nuevos y
actualizar los ya instalados.

## 1. Refrescar las bases de datos

Sincroniza siempre primero la metadata de los repositorios:

```bash
xpm sync
```

## 2. Instalar paquetes

Instala uno o varios paquetes por nombre:

```bash
xpm install <package>
xpm install <package1> <package2>
```

Variantes útiles:

```bash
xpm install --download-only <package>
xpm install --as-deps <package>
xpm install --as-explicit <package>
```

## 3. Actualizar paquetes instalados

Actualiza todos los paquetes instalados a las versiones disponibles:

```bash
xpm upgrade
```

Omite paquetes o grupos concretos durante la actualización:

```bash
xpm upgrade --ignore <package>
xpm upgrade --ignoregroup <group>
```

Previsualiza o descarga sin confirmar la transacción:

```bash
xpm upgrade --print
xpm upgrade --download-only
```

## 4. Rutina recomendada

Para mantenimiento normal:

```bash
xpm sync
xpm upgrade
```

## Notas

- Usa `--no-confirm` en scripts de automatización.
- Usa `--config`, `--root`, `--dbpath` y `--cachedir` para entornos aislados.
- `xpm upgrade` refresca primero las bases de sync; ejecutar `xpm sync` justo
  antes es opcional.
- En instalaciones no-root (con `root_dir` personalizado), `xpm` crea shims en
  `~/.local/bin` y añade las líneas de PATH en `~/.bashrc` y `~/.zshrc`.
- Si la shell actual no encuentra un comando recién instalado, ejecuta
  `hash -r` o recarga la configuración (`source ~/.zshrc` o
  `source ~/.bashrc`).
- Si el manifiesto local `files` está corrupto, repáralo desde `.MTREE` sin
  tocar los archivos instalados: `xpm check --repair`.
