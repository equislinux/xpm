# Integración con Kavrion

`xpm kavrion` muestra el estado de la política de kernels Kavrion, el perfil
activo, el proveedor de `linux` y los módulos KMA instalados. Los comandos son
de solo lectura salvo `xpm kavrion profile`, que cambia
`/etc/kavrion/profile`, y `xpm kavrion modules index`, que regenera el índice
de módulos.

La política se documenta en [kernel-policy.md](kernel-policy.md). Esta página
cubre los comandos de operación, el formato de metadatos de módulo, el índice
y el diagnóstico de dependencias versionadas de `linux`.

## Activación opt-in

La integración Kavrion no está activa por defecto: un xpm genérico no carga la
política ni altera `install`, `upgrade` o `remove`. Es un requisito para
upstream que toda la integración sea opt-in. Se activa con el paquete
`kavrion-kernel-policy`, creando `/etc/kavrion/profile`, definiendo
`XPM_KERNEL_POLICY`/`XPM_KAVRION_PROFILE` o forzándola con `XPM_KAVRION=1`;
`XPM_KAVRION=0` la desactiva aunque existan los ficheros. La detección completa
está en [kernel-policy.md](kernel-policy.md).

Con Kavrion desactivado, los comandos `xpm kavrion` siguen disponibles como
diagnóstico, pero no se usan para transacciones. `xpm kavrion status` muestra
`enabled: false` (y `activation`) en `--json`, y en texto
`Kavrion mode: disabled (...)`. La política que imprime es el suelo embebido
como referencia, marcado `built-in reference; not applied`.

## Comandos

| Comando | Uso |
|---------|-----|
| `xpm kavrion status [--json]` | Perfil activo, ruta/estado de la política, proveedor, módulos y paquetes protegidos |
| `xpm kavrion profile [NAME] [--dry-run] [--json]` | Consultar o cambiar `/etc/kavrion/profile` de forma atómica |
| `xpm kavrion policy [show\|check\|rules] [--json]` | Mostrar, validar o listar perfiles y reglas |
| `xpm kavrion modules [list\|index\|check] [--json]` | Listar módulos, regenerar `modules.dep` o validar metadata/kernel/ABI |
| `xpm kavrion providers [--json]` | Mapear `linux` a su proveedor y listar kernels bloqueados |

`policy` usa `show` por defecto y `modules` usa `list`. `--json` imprime un
único documento JSON (con formato) en stdout. Un `check` que falla sigue
imprimiendo su JSON antes de salir con código 1.

Todos los comandos respetan `--root`, `--sysroot` y las opciones de
configuración. Para tests o sistemas montados:

```bash
xpm --root /tmp/root kavrion status
xpm --root /tmp/root kavrion modules check
```

En modo Kavrion la política se lee de
`<root>/usr/share/kavrion/kernel-policy/policy.toml` y los overrides de
`<root>/etc/kavrion/kernel-policy.d`. `XPM_KERNEL_POLICY`,
`XPM_KERNEL_POLICY_DIR` y `XPM_KAVRION_PROFILE` siguen teniendo precedencia,
igual que en el camino de instalación. Con el modo desactivado estos comandos
son solo diagnóstico y ninguna transacción aplica lo que muestran.

## Estado

```bash
xpm kavrion status
xpm kavrion status --json
```

`status` muestra:

- el perfil activo y el fichero de perfil;
- si Kavrion está activado y por qué (`activation`);
- la ruta de la política, su origen (`file` o suelo de seguridad embebido),
  esquema, número de perfiles y reglas, o el error de validación. En modo
  desactivado el origen es el suelo embebido de referencia;
- el proveedor configurado (`kavrion-kernel` por defecto), su versión
  instalada y la última versión disponible en las bases de sync;
- el número de módulos instalados, incidencias de validación y si existe el
  índice;
- los paquetes cubiertos por reglas `protect` para el perfil activo.

`status` no falla si la política es inválida: muestra el error para poder
diagnosticar un sistema roto. Usa `xpm kavrion policy check` cuando el código
de salida deba controlar automatización.

## Perfil

```bash
xpm kavrion profile                        # consultar
xpm kavrion profile arch-compat            # escribir el perfil de forma atómica
xpm kavrion profile arch-compat --dry-run  # mostrar sin escribir
xpm kavrion profile --json
```

El perfil debe existir en la política. La escritura va a
`<root>/etc/kavrion/profile`: crea el directorio padre, escribe un fichero
temporal en el mismo directorio y lo renombra de forma atómica. Si el valor no
cambia no se reescribe. Cambiar el perfil del root real exige root; `--root`
está pensado para tests y sistemas montados.

`XPM_KAVRION_PROFILE` sigue teniendo precedencia sobre el fichero en el
proceso actual; el comando avisa cuando esa variable está definida.

## Política

```bash
xpm kavrion policy show
xpm kavrion policy show --json    # documento completo
xpm kavrion policy check
xpm kavrion policy rules
xpm kavrion policy rules --json   # perfiles y reglas
```

`check` carga la política, aplica overrides locales, valida esquema, acciones
de reglas, globs, perfiles y acciones de paquete, y sale con código distinto de
cero si algo falla. `show --json` serializa la política validada; `rules
--json` devuelve solo el mapa `profiles` y el array `rules`.

## Proveedores

```bash
xpm kavrion providers
xpm kavrion providers --json
```

La salida mapea cada entrada de `kernel.provider_provides` (normalmente
`linux`) al proveedor configurado y lista:

- `blocked_kernels`: nombres de `kernel.provider_conflicts` más paquetes
  explícitos de reglas `block`/`deny` que empiezan por `linux`, excluyendo las
  excepciones de la regla;
- `blocked_patterns`: patrones como `linux-*` y `linux[0-9]*`.

La lista refleja el perfil activo. Es solo diagnóstico; install, upgrade y
remove aplican la política solo cuando el modo Kavrion está activado.

## Módulos

Un paquete de módulo instala:

```text
/usr/lib/kavrion/modules/<kernel-version>/<name>.kmod
/usr/lib/kavrion/modules/<kernel-version>/<name>.toml
```

`<kernel-version>` es el nombre del directorio del kernel (por ejemplo
`7.3.8.arch1-1-kavrion`). El nombre del módulo debe coincidir con el stem de
`.toml`/`.kmod` y con el campo `name`.

### Metadatos schema 1

```toml
schema = 1                 # opcional, por defecto 1
name = "virtio-net"
version = "1.2.3"
release = 1
description = "Driver de red virtio"
license = "GPL-2.0-only"
kernel = "7.3.8.arch1-1-kavrion"
abi_major = 1
abi_minor = 0
depends = ["kavrion-module-other>=1"]  # opcional
params = ["debug=0"]                   # opcional
```

`name`, `version`, `release`, `description`, `license`, `kernel`,
`abi_major` y `abi_minor` son obligatorios. `schema` puede omitirse; cualquier
valor distinto de 1 se rechaza. Las claves desconocidas se ignoran.

### Listar y validar

```bash
xpm kavrion modules list
xpm kavrion modules list --json
xpm kavrion modules check
xpm kavrion modules check --json
```

`check` valida:

- TOML, esquema y campos obligatorios;
- `name` contra el stem del fichero y `kernel` contra el directorio;
- que el `.kmod` exista y no esté vacío;
- que exista el directorio del kernel en
  `/usr/lib/kavrion/kernel/<kernel>`;
- `abi_major`/`abi_minor` contra `<kernel>/module-abi`, leído como
  `KMA <major>[.<minor>]` (también se acepta `<major>[.<minor>]`).

El major de ABI del módulo debe coincidir con el del kernel; el minor del
módulo no puede ser más nuevo que el del kernel cuando este lo registra.
`check` sale con código distinto de cero si hay incidencias.

`check` no parsea secciones ELF, no verifica firmas y no carga el módulo. Eso
corresponde al cargador del kernel y a la capa de firmas de paquetes.

### Índice

```bash
xpm kavrion modules index
```

El índice es el fichero consolidado
`<root>/usr/lib/kavrion/modules/modules.dep`. Cada línea es:

```text
<name>\t<version>\t<kernel>\t<kernel>/<name>.kmod
```

Las líneas se ordenan por kernel y luego por nombre de módulo; la ruta es
relativa a `/usr/lib/kavrion/modules`, así que el índice sigue siendo válido
dentro de un chroot o un root montado. No hay cabecera.

La escritura es atómica e idempotente: si el contenido es idéntico no se
reescribe. El índice exige metadatos schema 1 parseables con nombre y kernel
coherentes con el layout y un `.kmod` no vacío; un error de metadatos o de
fichero aborta la operación y deja el índice anterior intacto. `modules check`
valida además el directorio instalado del kernel y la ABI del módulo. Un árbol vacío produce un
índice vacío.

### Acción de transacción

La acción de política `module-index` usa esta misma implementación tras una
transacción confirmada. No ejecuta `depmod`, `modprobe` ni ningún comando
externo. El resultado (`ok`, número de módulos, ruta y si cambió el fichero)
queda en el journal de la transacción y se imprime como
`:: policy: action module-index ...`. Un fallo de acción nunca revierte una
transacción ya confirmada.

## Dependencias versionadas de `linux`

`kavrion-kernel` provee `linux` sin versión. Una petición como `linux>=6.0`
no puede satisfacerla el proveedor. xpm lo diagnostica antes del resolvedor:

- **Petición explícita** (`xpm install 'linux>=6.0'`): falla con un error de
  política que nombra al proveedor y sugiere
  `--assume-installed linux=<version>` o `--force` para instalar un kernel
  Linux Arch real.
- **Dependencia directa de un paquete explícito** (por ejemplo `nvidia-open`
  con `depends=('linux>=6.0')`): falla con un error que nombra al paquete que
  la declara, en lugar del mensaje genérico
  `Unsolvable(Conflict ...)`.
- `--assume-installed linux=6.12.1` satisface la restricción sin instalar
  Linux.
- `--force` permite un paquete `linux` real y registra el override como
  siempre.

Solo se diagnostican las dependencias directas de los paquetes nombrados en
la línea de comandos. Las restricciones versionadas de `linux` declaradas por
dependencias transitivas profundas siguen sujetas al conflicto genérico del
resolvedor; la política no siempre puede nombrar al declarante sin recorrer
todo el grafo.

## Limitaciones

- El índice es consolidado, no un `modules.dep` por versión de kernel. Los
  consumidores deben filtrar por la columna `kernel`.
- `modules check` no verifica firmas, estructura ELF, relocaciones ni imports
  de símbolos; solo valida metadatos de empaquetado y la ABI registrada.
- `kavrion profile` sobre el root real exige root. Con `--root` el fichero se
  escribe bajo el root y no hace falta privilegio.
- `module-index` cubre los ficheros instalados cuando se ejecuta. La política
  por defecto declara la acción para `kavrion-module-*`, así que instalar,
  actualizar o eliminar un paquete de módulo la dispara automáticamente; una
  política personalizada debe declararla o ejecutar `xpm kavrion modules index`.
- La acción de política nunca ejecuta comandos externos ni carga módulos en
  el kernel en ejecución.
