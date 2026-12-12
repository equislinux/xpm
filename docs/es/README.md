# Documentación de xpm (Español)

Versión del proyecto: `0.1.1`. La referencia de comandos en español es
[`cli.md`](cli.md); la versión inglesa está en [`../en/cli.md`](../en/cli.md).

## Guías

- [Inicio rápido](quick-start.md) — instalación, build desde fuente, primeros comandos y configuración.
- [Referencia CLI](cli.md) — comandos, flags, variables de entorno y códigos de salida.
- [Uso](usage.md) — guía práctica de comandos y configuración.
- [Arquitectura](architecture.md) — diseño interno, módulos, transacciones y datos.
- [Resumen y estado](overview-and-status.md) — alcance, estado actual y problemas conocidos.
- [Mapa de módulos](module-map.md) — índice del árbol de fuentes y "¿dónde encuentro…?".
- [Notas de integración](future-integration.md) — trabajo pendiente antes de que xpm sea la vía principal.
- [Instalar y actualizar](install-and-upgrade.md) — flujo rápido de instalación y upgrades.
- [Política de kernels Kavrion](kernel-policy.md) — datos de política opt-in, `--force` y perfil activo.
- [Integración con Kavrion](kavrion-integration.md) — comandos `xpm kavrion` opt-in, metadatos/índice de módulos y diagnóstico de `linux` versionado.
- [Firmas y keyring](signing.md) — bootstrap del repositorio firmado y resolución de problemas.
- [Destinos de fetch](fetch-targets.md) — layout de repositorios, mirrors y comportamiento de red.
- [Generaciones](generations.md) — generaciones, snapshots e integración con el arranque.
- [Resolver](resolver.md) — resolver de dependencias y modelo de proveedores.
- [Integración con xpkg](integration.md) — relación con xpkg, x-repo y la distro X.
- [Independencia de pacman](independence.md) — hoja de ruta para no depender de pacman/libalpm.
- [Ejemplo de fetch completo](xfetch-full-flow.md) — flujo de instalación de extremo a extremo.

## Convenciones

- La referencia de comandos está en [`cli.md`](cli.md); la versión inglesa está
  en [`../en/cli.md`](../en/cli.md).
- Las guías en español viven en este directorio y las inglesas en
  [`../en/`](../en/README.md).
- Los ejemplos de configuración deben coincidir con `etc/xpm.conf.example` y
  con los defaults de `crates/xpm-core/src/config/types.rs`.
