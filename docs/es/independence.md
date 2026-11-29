# Hoja de ruta de independencia del stack X

Objetivo: usar repositorios de Arch y AUR sin invocar ni enlazar pacman,
manteniendo una capa de compatibilidad para el ecosistema que aún espera
pacman.

## Base actual

- [x] xpm gestiona las transacciones install/remove/upgrade del sistema activo.
- [x] xpm parsea las bases de sync de Arch y verifica firmas/checksums.
- [x] xpm-aur resuelve metadata de AUR e instala paquetes oficiales con xpm.
- [x] Los builds limpios de AUR comparten una plantilla `base-devel` y aíslan
      cada build en una copia desechable.
- [x] Existen payloads remotos firmados para el aprovisionamiento posterior.
- [x] Los chroots de `xpm build` solo necesitan `arch-chroot`; no se usa
      `pacstrap`.
- [x] xpm-aur instala dependencias de build con xpm y ejecuta
      `makepkg --nodeps`.
- [x] El shim de pacman cubre `/usr/local/bin/pacman` y `/usr/bin/pacman`
      dentro de roots desechables.
- [x] Los defaults nativos usan `/var/lib/xpm`, `/var/cache/xpm/pkg`,
      `/var/log/xpm.log` y `/etc/xpm/gnupg`; la DB/keyring de pacman son
      opt-ins explícitos de compatibilidad.
- [x] `--no-alpm-hooks` / `alpm_hooks = false` puede omitir hooks de pacman que
      invocan pacman (por ejemplo `pacman -Qoq` de mkinitcpio).
- [ ] `libalpm` no se usa (y no debe ser necesario para la operación normal).

## P0 — Sacar pacman del bootstrap de build

- [x] Añadir `xpm bootstrap --root DIR [packages...]`.
- [x] Arrancar un root vacío con xpm: sync, filesystem, bash y el resto.
- [x] Usar el keyring nativo/efectivo para verificar; nunca ejecutar pacman.
- [x] Hacer que `xpm build --chroot` use xpm bootstrap en vez de `pacstrap`.
- [x] Sustituir `pacman -U /preinstall/*` por install local con xpm.
- [x] Cachear/reutilizar el root de bootstrap; evitar crear base-devel por AUR
      base.
- [x] Probar un build de root limpio como usuario xpm-aur no-root.
- [ ] Probar un build de root limpio sin pacman en PATH; xpm aún necesita un
      shim de compatibilidad para makepkg.
- [x] Corregir permisos del shim en builds no-root; el shim/xpm se instalan en
      la copia del chroot propiedad de root con sudo.
- [x] Crear `/proc`, `/sys`, `/dev`, `/run` y `/tmp` en el root de
      bootstrap/chroot antes de arch-chroot.
- [ ] Eliminar la llamada restante a pacman de makepkg al generar `.BUILDINFO`.

## P1 — Dependencias de build de AUR sin pacman

Estado: `xpm bootstrap` y el bootstrap del chroot están implementados. Un build
de prueba creó un root base-devel limpio con xpm, pero `makepkg` todavía invocó
pacman al generar `.BUILDINFO`; ese es el siguiente bloqueo concreto.

- [x] Ejecutar `makepkg --nodeps` en el chroot.
- [x] Resolver `depends`, `makedepends` y `checkdepends` desde metadata de AUR.
- [x] Instalar dependencias oficiales de build en el chroot con xpm.
- [x] Instalar artefactos de dependencias AUR con xpm, preservando el orden.
- [ ] Mantener deterministas los artefactos de split packages y el orden de
      preinstall.
- [ ] Detectar y reportar PKGBUILDs que todavía llaman a pacman.

## P2 — Compatibilidad con make y el gestor de paquetes

- [x] Añadir un shim mínimo de `pacman` para makepkg (`-Qi`, `-Qq`, `-T`, `-S`,
      `-U`, `-R`); validado contra un build limpio.
- [ ] Cubrir los comandos que usan makepkg y scripts AUR comunes (`-Q`, `-T`,
      `-Qq`, `-Qm`, `-U`, `-S`, `-R`, `-Sy`, `-Syu`, `--version`).
- [ ] Mantener la DB local y el keyring de pacman legibles/escribibles cuando
      el modo compatibilidad esté habilitado explícitamente.
- [ ] Implementar o validar `provides`, `replaces`, `conflicts`, `groups`,
      hooks y semántica de scriptlets contra pacman.
- [ ] Añadir un test de auditoría que falle si código nuevo invoca pacman.

## P3 — Independencia total

- [ ] Sustituir `makepkg` por un builder PKGBUILD nativo de xpm (o vendorizarlo).
- [ ] Implementar un bootstrap/keyring nativo sin `pacman-key`.
- [ ] Verificar sync de repo DB, firmas, paquetes y DB local en el handoff
      pacman/xpm.
- [ ] Definir la base X sin dependencia de pacman en runtime (o mantenerlo solo
      como paquete opcional de compatibilidad).
- [ ] Validar paquetes AUR comunes, split packages, VCS packages y hooks.

## Definición de "100% independiente"

- Una instalación completa y un build AUR pueden correr sin ejecutable pacman y
  sin libalpm enlazada.
- Los repositorios Arch siguen funcionando por URL y formato de base de datos.
- AUR sigue funcionando mediante metadata, PKGBUILDs y artefactos.
- Los shims de compatibilidad son opcionales, no necesarios para el flujo propio
  de xpm.
- Auditoría: `strace`/tests no muestran uso de `pacman` o `libalpm` en rutas
  normales.
