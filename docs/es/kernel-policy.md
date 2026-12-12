# Política de kernels Kavrion

xpm aplica la política de kernels Kavrion durante la resolución de
instalaciones cuando el sistema ha optado por Kavrion. `kavrion-kernel-policy`
es un paquete de datos: incluye un TOML que xpm parsea, valida y aplica. Si la
política no se puede cargar o validar en modo Kavrion, xpm falla cerrado.

## Activación opt-in (requisito para upstream)

La integración Kavrion está desactivada por defecto. Un xpm genérico no carga
la política, no filtra candidatos, no bloquea `linux`, no omite scriptlets ni
hooks ALPM y no ejecuta acciones Kavrion. Este es el comportamiento upstream y
la integración opt-in es un requisito para que xpm pueda publicarse como
gestor genérico.

La detección usa el root de configuración (`root_dir`, `--root` o `--sysroot`)
y esta precedencia:

1. `XPM_KAVRION=1` fuerza el modo Kavrion; `XPM_KAVRION=0` lo desactiva aunque
   existan política y perfil. Cualquier otro valor es un error tipado.
2. `XPM_KERNEL_POLICY` o `XPM_KAVRION_PROFILE` definidos activan el modo.
3. `<root>/etc/kavrion/profile` existe.
4. `<root>/usr/share/kavrion/kernel-policy/policy.toml` existe.

El perfil Kavrion se activa instalando el paquete de política o creando
`/etc/kavrion/profile`. Para desactivarlo de forma explícita en un sistema que
tenga ambos, usa `XPM_KAVRION=0`.

`xpm kavrion status` muestra `enabled` y `activation` en `--json` y una línea
`Kavrion mode` en texto. Con el modo desactivado, el suelo embebido se muestra
solo como referencia (`built-in reference; not applied`) y nunca se usa para
una transacción. El resto de comandos `xpm kavrion` siguen existiendo como
diagnóstico de los datos instalados.

## Ficheros y perfil

| Ruta | Uso |
|------|-----|
| `/usr/share/kavrion/kernel-policy/policy.toml` | Política por defecto (`schema = 1`) |
| `/etc/kavrion/profile` | Perfil activo: `kavrion` (por defecto) o `arch-compat` |
| `/etc/kavrion/kernel-policy.d/*.toml` | Overrides locales, en orden lexicográfico |

Los overrides pueden añadir reglas, filtros de hooks y acciones. No pueden
quitar el suelo de seguridad embebido ni debilitar las reglas `deny`.

Para tests y entornos aislados, xpm también lee `XPM_KERNEL_POLICY`,
`XPM_KERNEL_POLICY_DIR` y `XPM_KAVRION_PROFILE`. Los sistemas de producción
usan las rutas anteriores. `XPM_KERNEL_POLICY` y `XPM_KAVRION_PROFILE` también
activan el modo Kavrion cuando están definidos; `XPM_KAVRION` decide sobre
ambos.

## Cómo aplica la política `xpm install`

Con el modo Kavrion activado:

1. **Peticiones explícitas**: se comprueban antes de resolver. Los kernels Arch
   conocidos (`linux`, `linux-lts`, `linux-zen`, `linux-hardened`, ...) se
   rechazan con un mensaje que nombra `kavrion-kernel`.
2. **Candidatos**: los bloqueados por la política se eliminan del pool del
   resolvedor antes de expandir grupos y resolver, de modo que un `linux`
   bloqueado no puede ganar a `kavrion-kernel` por `provides`.
3. **Plan resuelto**: se comprueba otra vez. Las reglas `require` exigen un
   proveedor de kernel, las reglas `deny` abortan la transacción y las `warn`
   se imprimen. Las excepciones como `linux-firmware`, `linux-firmware-*` y
   `linux-api-headers` siguen siendo instalables.
4. **`--force`** anula las reglas `block` de esa transacción y emite un aviso.
   Nunca anula reglas `deny` ni la verificación de firmas.
5. **`upgrade`** aplica el mismo filtrado de candidatos y comprobaciones del
   plan. Actualizar `kavrion-kernel` sigue permitido; actualizar `linux` u otro
   kernel bloqueado falla salvo con `--force`. Los reemplazos que eliminarían
   un paquete `protect` también exigen `--force`.
6. **`remove`** comprueba las reglas `protect` y `deny` de cada paquete del
   plan de eliminación, incluidos los objetivos recursivos/cascade. Un paquete
   protegido necesita `--force`; `deny` aborta siempre.

```bash
xpm install kavrion-kernel          # Proveedor; ningún kernel Arch
xpm install nvidia-open --print     # Resuelve linux con kavrion-kernel
xpm install linux --force           # Permitido, con aviso
```

Cuando el modo Kavrion está activo y `kavrion-kernel-policy` no está
instalado, xpm aplica un suelo embebido que sigue bloqueando los kernels Arch
conocidos. Solo `--force` anula ese suelo; una política corrupta (`schema = 2`,
reglas inválidas, perfil desconocido) aborta el comando. Con el modo
desactivado no se carga ningún suelo: `linux` es un paquete normal.

## Aplicación en la transacción

Con el modo Kavrion activado, la política también se conecta a las
transacciones de `install`, `upgrade` y `remove`, no solo a la planificación.
Con el modo desactivado ninguna de estas capas se aplica:

- **Scriptlets**: un paquete que casa con `[hooks].skip_scriptlets` no ejecuta
  sus funciones `.INSTALL` aunque `scriptlet_mode = "auto"`. xpm imprime
  `:: policy: scriptlet skipped for <paquete>`. Un `--scriptlets require`
  explícito gana al skip de la política y se registra como override.
- **Hooks ALPM**: antes de ejecutar un hook, xpm comprueba sus targets contra
  `[hooks].deny_targets` y el comando de `Exec` contra
  `[hooks].deny_commands`. Un hook denegado se omite con
  `:: policy: ALPM hook <nombre> skipped: <motivo>`. Los hooks de kernel y los
  comandos `mkinitcpio`, `depmod` y `pacman` declarados en la política nunca
  se ejecutan.
- **Acciones**: tras el commit, xpm consulta `[[actions]]` para cada paquete y
  operación. `kernel-sync` ejecuta `x kernel sync` si `x` está en `PATH` o
  existe `/usr/bin/x`; si falta `x`, solo avisa. `policy-reload` recarga y
  valida la política activa sin ejecutar comandos. `module-index` regenera
  `/usr/lib/kavrion/modules/modules.dep` de forma atómica (ver
  [Integración con Kavrion](kavrion-integration.md)). `boot-sync` se valida
  pero aún no está implementada y solo avisa. Las acciones desconocidas las
  rechaza el validador.
- **Journal**: cada acción ejecutada, omitida o fallida queda en el journal de
  la transacción (`actions`: paquete, acción, operación, resultado). Se puede
  consultar con `xpm history --json`. Un fallo de acción nunca revierte una
  transacción ya confirmada. Las transacciones con `--force` registran además
  un array `forced` con `package`, `operation` y el motivo `policy --force`,
  escrito antes de modificar el sistema de ficheros. Ese array solo se escribe
  cuando hay una política activa; en modo genérico `--force` conserva su
  significado previo.

## Perfiles

- `kavrion` — vía soportada: los repositorios Arch no son la fuente del kernel
  y el proveedor Kavrion satisface `linux`.
- `arch-compat` — userland Arch con la misma política de kernel. El tratamiento
  de cabeceras lo define la política (`linux_headers = "deny-unless-forced"`).

En modo Kavrion el perfil se lee de `/etc/kavrion/profile`;
`XPM_KAVRION_PROFILE` tiene precedencia para pruebas. Con el modo desactivado
el perfil no se consulta para transacciones.

## Limitaciones actuales

- `xpm upgrade --force` conserva su significado previo de forzar la
  reinstalación de paquetes ya al día además de anular bloqueos de política;
  espera una transacción más grande si solo lo usas para permitir un kernel
  bloqueado.
- Actualizar un paquete protegido normalmente está permitido; solo se
  comprueba `protect` en reemplazos que lo eliminan.
- Una petición o dependencia directa versionada de `linux` (por ejemplo
  `linux>=6`) falla con un diagnóstico de política antes de resolver: el
  proveedor solo anuncia `linux` sin versión. Usa
  `--assume-installed linux=<version>` para satisfacerla o `--force` para
  instalar un kernel Arch real. Las restricciones versionadas de dependencias
  transitivas profundas siguen apareciendo como conflictos genéricos del
  resolvedor.
- Las acciones usan el `x` del host (`PATH` o `/usr/bin/x`). Con `--root`
  distinto de `/`, xpm pasa `X_KERNEL_KAVRION_DIR`, `X_KERNEL_ESP_DIR` y
  `X_KERNEL_SYNC_ALLOW_NONROOT=1` para apuntar al árbol de destino; el estado
  de generaciones sigue dependiendo del tooling `x`. No pueden revertir un
  commit ya confirmado.
