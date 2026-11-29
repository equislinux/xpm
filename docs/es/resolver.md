# Motor de resolución de dependencias

Resumen del resolver nativo basado en SAT implementado en
`xpm-core::resolver`.

---

## Arquitectura

El resolver vive en `crates/xpm-core/src/resolver/` y se organiza en cuatro
módulos:

| Módulo | Archivo | Propósito |
|--------|---------|-----------|
| `version` | `version.rs` | Parsing y comparación de versiones compatible con ALPM |
| `dependency` | `dependency.rs` | Parsing y matching de constraints de dependencia |
| `types` | `types.rs` | Package pool y puente de interning hacia resolvo |
| `provider` | `provider.rs` | Implementación de `Interner` + `DependencyProvider` |

Un módulo adicional `tests.rs` contiene tests de integración que ejercitan el
pipeline completo del solver.

---

## Dependencias externas

| Crate | Versión | Rol |
|-------|---------|-----|
| **resolvo** | 0.10 | Solver SAT CDCL: aprendizaje de cláusulas, unit propagation y backtracking |
| **itertools** | 0.14 | Dependencia transitiva de resolvo (no se usa directamente) |

El resolver delega toda la mecánica SAT (codificación CNF, watched literals,
CDCL) a resolvo. xpm solo aporta el **modelo de datos** y la implementación del
trait **DependencyProvider**.

---

## Detalle de módulos

### `version` — Parsing y comparación de versiones

Implementa el algoritmo `vercmp` de ALPM en Rust puro.

- Struct **`Version`** con campos `epoch`, `pkgver`, `pkgrel`.
- Parsea el formato `[epoch:]pkgver[-pkgrel]`.
- Comparación segmento a segmento: los segmentos numéricos se comparan como
  enteros y los alfabéticos lexicográficamente. Un segmento numérico gana a uno
  alfabético cuando los tipos difieren.
- Implementa `Ord`, `Display`, `Hash`, `Eq` y `Clone`.

### `dependency` — Constraints de dependencia

Parsea strings de dependencia de ALPM y los evalúa contra versiones candidatas.

- Enum **`Operator`**: `Ge (>=)`, `Le (<=)`, `Gt (>)`, `Lt (<)`, `Eq (=)`.
- Struct **`DepConstraint`**: `name`, `op` opcional y `version` opcional.
- `DepConstraint::parse("glibc>=2.38")` → `{ name: "glibc", op: Ge, version: "2.38" }`.
- `DepConstraint::matches(&Version)` devuelve `true` cuando el candidato cumple
  la constraint (sin constraint siempre coincide).

### `types` — Package pool

La capa de interning que traduce el modelo de xpm al sistema de IDs opacos de
resolvo.

- **`PackageCandidate`** — una versión instalable con `name`, `version`,
  `depends`, `conflicts`, `provides`, `optdepends`.
- **`PackagePool`** — arena central que gestiona:
  - `NameId` ↔ nombres de paquete
  - `SolvableId` ↔ entradas `PackageCandidate`
  - `VersionSetId` ↔ constraints de versión (con flag `negated` para conflictos)
  - `VersionSetUnionId` ↔ uniones de version sets
  - `StringId` ↔ strings interned arbitrarios

El pool expone `intern_version_set` (dependencias normales) e
`intern_conflict_version_set` (conflictos: el match se invierte para que la
semántica de resolvo de "prohibir lo que no coincide" prohíba correctamente los
candidatos que sí coinciden).

### `provider` — DependencyProvider

**`XpmProvider`** envuelve un `PackagePool` e implementa dos traits de resolvo:

1. **`Interner`** — métodos de display para solvables, nombres, version sets y
   uniones; resuelve IDs contra el pool.
2. **`DependencyProvider`** — alimenta el solver con los paquetes:
   - `filter_candidates` — evalúa cada candidato contra una constraint de
     versión (respeta `negated` en conflictos).
   - `get_candidates` — devuelve todos los solvable IDs de un nombre.
   - `sort_candidates` — versión más alta primero (preferida).
   - `get_dependencies` — traduce `depends` a *requirements* de resolvo y
     `conflicts` a *constrains*.

---

## Flujo de resolución

```text
PackageCandidate[]          DepConstraint.parse()
        │                          │
        ▼                          ▼
   PackagePool  ──────────►  XpmProvider
        │                          │
        │   intern names,          │ implements Interner
        │   solvables,             │ + DependencyProvider
        │   version sets           │
        ▼                          ▼
                    Solver::new(provider)
                           │
                           ▼
                  solver.solve(problem)
                           │
                           ▼
              Result<Vec<SolvableId>, Error>
```

1. Construir un `PackagePool` y añadir todos los candidatos conocidos.
2. Internar version sets para cada dependencia y conflicto.
3. Envolver el pool en un `XpmProvider`.
4. Construir un `Problem` con los requisitos raíz (paquetes que el usuario
   quiere instalar).
5. Llamar a `solver.solve(problem)`: resolvo devuelve el conjunto mínimo de
   `SolvableId` que satisface todas las constraints, o un error si no hay
   solución.

---

## Cobertura de tests

56 tests en total (14 de versiones + 16 de dependencias + 4 de tipos +
9 de integración + 13 de config/repo de otros módulos).

### Tests de integración (`tests.rs`)

| Test | Escenario |
|------|-----------|
| `solve_single_package_no_deps` | Instalar un paquete sin dependencias |
| `solve_picks_highest_version` | Tres versiones disponibles: el solver elige la más nueva |
| `solve_with_dependency` | Dependencia versionada `glibc>=2.38` |
| `solve_dependency_chain` | Cadena transitiva A → B → C |
| `solve_multiple_root_packages` | Dos peticiones raíz independientes |
| `solve_unsatisfiable_dependency` | Versión requerida no disponible: error |
| `solve_with_conflict` | `conflicts` de ALPM impide la instalación conjunta |
| `solve_version_constrained_dependency` | Elige la más alta del conjunto filtrado |
| `solve_shared_dependency` | Deduplicación de dependencia en diamante |
