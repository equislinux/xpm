# Kavrion Integration

`xpm kavrion` exposes the state of the Kavrion kernel policy, the active
profile, the `linux` provider and the installed KMA modules. The commands are
read-only except `xpm kavrion profile`, which changes
`/etc/kavrion/profile`, and `xpm kavrion modules index`, which regenerates the
module index.

The policy itself is documented in [kernel-policy.md](kernel-policy.md).
This page covers the operator commands, the module metadata format, the index
and the versioned-`linux` diagnostics.

## Opt-in activation

Kavrion integration is not active by default: a generic xpm does not load the
policy or alter `install`, `upgrade` or `remove`. Keeping the whole integration
opt-in is an upstream requirement. It is enabled by the
`kavrion-kernel-policy` package, by creating `/etc/kavrion/profile`, by
defining `XPM_KERNEL_POLICY`/`XPM_KAVRION_PROFILE`, or by forcing it with
`XPM_KAVRION=1`; `XPM_KAVRION=0` disables it even when the files exist. The
full detection rules live in
[kernel-policy.md](kernel-policy.md).

With Kavrion disabled, the `xpm kavrion` commands remain available as
diagnostics but are not used for transactions. `xpm kavrion status` reports
`enabled: false` (plus `activation`) in `--json`, and
`Kavrion mode: disabled (...)` in text. The policy it prints is the embedded
floor shown as a reference, marked `built-in reference; not applied`.

## Commands

| Command | Purpose |
|---------|---------|
| `xpm kavrion status [--json]` | Active profile, policy path/state, provider, module count and protected packages |
| `xpm kavrion profile [NAME] [--dry-run] [--json]` | Query or atomically change `/etc/kavrion/profile` |
| `xpm kavrion policy [show\|check\|rules] [--json]` | Show the policy, validate it, or list profiles and rules |
| `xpm kavrion modules [list\|index\|check] [--json]` | List modules, regenerate `modules.dep`, or validate metadata/kernel/ABI |
| `xpm kavrion providers [--json]` | Map `linux` to its provider and list blocked kernels |

`policy` defaults to `show` and `modules` defaults to `list`. `--json` always
prints a single JSON document (pretty-printed) to stdout. A failing `check`
still prints its JSON result before exiting with status 1.

All commands honour the global `--root`, `--sysroot` and configuration
options. Tests and recovery environments can point at an isolated tree:

```bash
xpm --root /tmp/root kavrion status
xpm --root /tmp/root kavrion modules check
```

In Kavrion mode the policy is read from
`<root>/usr/share/kavrion/kernel-policy/policy.toml` with overlays from
`<root>/etc/kavrion/kernel-policy.d`. `XPM_KERNEL_POLICY`,
`XPM_KERNEL_POLICY_DIR` and `XPM_KAVRION_PROFILE` keep precedence over the
root-relative paths, as in the install path. With the mode disabled these
commands are diagnostics only and no transaction applies what they show.

## Status

```bash
xpm kavrion status
xpm kavrion status --json
```

`status` reports:

- the active profile and the profile file;
- whether Kavrion is enabled and why (`activation`);
- the policy path, source (`file` or built-in safety floor), schema, number of
  profiles and rules, or the validation error. In disabled mode the source is
  the built-in reference floor;
- the configured provider (`kavrion-kernel` by default), its installed
  version and the newest version available in the sync databases;
- the number of installed module records, validation issues and whether the
  index exists;
- packages covered by `protect` rules for the active profile.

`status` does not fail when the policy is invalid; it reports the error so a
failed system can still be inspected. Use `xpm kavrion policy check` when the
exit status must gate automation.

## Profile

```bash
xpm kavrion profile                       # query
xpm kavrion profile arch-compat            # atomically write the profile
xpm kavrion profile arch-compat --dry-run  # print without writing
xpm kavrion profile --json
```

The profile name must exist in the policy. The write goes to
`<root>/etc/kavrion/profile`, creates the parent directory, writes a temporary
file in the same directory and renames it atomically. An unchanged value is
not rewritten. Changing the profile on the live root requires root privileges;
`--root` is intended for tests and mounted systems.

`XPM_KAVRION_PROFILE` still overrides the file for the current process; the
command warns when that variable is set.

## Policy

```bash
xpm kavrion policy show
xpm kavrion policy show --json    # full policy document
xpm kavrion policy check
xpm kavrion policy rules
xpm kavrion policy rules --json   # profiles and rules
```

`check` loads the policy, applies local overlays, validates schema, rule
actions, globs, profiles and package actions, and exits non-zero on any error.
`show --json` serializes the validated policy; `rules --json` returns the
`profiles` map and `rules` array only.

## Providers

```bash
xpm kavrion providers
xpm kavrion providers --json
```

The output maps every `kernel.provider_provides` entry (normally `linux`) to
the configured provider and lists:

- `blocked_kernels`: names from `kernel.provider_conflicts` plus explicit
  `block`/`deny` rule packages that start with `linux`, excluding rule
  exceptions;
- `blocked_patterns`: glob patterns such as `linux-*` and `linux[0-9]*`.

The list reflects the active profile. It is diagnostic only; install,
upgrade and remove enforce the policy only when Kavrion mode is enabled.

## Modules

A module package installs:

```text
/usr/lib/kavrion/modules/<kernel-version>/<name>.kmod
/usr/lib/kavrion/modules/<kernel-version>/<name>.toml
```

`<kernel-version>` is the kernel directory name (for example
`7.3.8.arch1-1-kavrion`). The module name must match the `.toml`/`.kmod` file
stem and the `name` field.

### Metadata schema 1

```toml
schema = 1                 # optional, defaults to 1
name = "virtio-net"
version = "1.2.3"
release = 1
description = "Virtio network driver"
license = "GPL-2.0-only"
kernel = "7.3.8.arch1-1-kavrion"
abi_major = 1
abi_minor = 0
depends = ["kavrion-module-other>=1"]  # optional
params = ["debug=0"]                   # optional
```

`name`, `version`, `release`, `description`, `license`, `kernel`,
`abi_major` and `abi_minor` are required. `schema` may be omitted; any value
other than 1 is rejected. Additional keys are ignored.

### Listing and validation

```bash
xpm kavrion modules list
xpm kavrion modules list --json
xpm kavrion modules check
xpm kavrion modules check --json
```

`check` validates:

- metadata TOML, schema and required fields;
- `name` against the file stem and `kernel` against the directory;
- the presence and non-empty size of the `.kmod` file;
- the kernel directory under `/usr/lib/kavrion/kernel/<kernel>`;
- `abi_major`/`abi_minor` against `<kernel>/module-abi`, which is read as
  `KMA <major>[.<minor>]` (plain `<major>[.<minor>]` is also accepted).

Module ABI major must match the kernel; the module minor must not be newer
than the kernel minor when the kernel records one. `check` exits non-zero when
any issue exists.

`check` does not parse the ELF sections, verify signatures or load the
module. Those checks belong to the kernel loader and the package signature
layer.

### Index

```bash
xpm kavrion modules index
```

The index is the consolidated file
`<root>/usr/lib/kavrion/modules/modules.dep`. Each line is:

```text
<name>\t<version>\t<kernel>\t<kernel>/<name>.kmod
```

Lines are sorted by kernel and then module name; the path is relative to
`/usr/lib/kavrion/modules`, so the index is valid inside a chroot or mounted
root. There is no header.

The write is atomic and idempotent: identical content is not rewritten. The
index requires parseable schema 1 metadata with a name and kernel matching the
file layout plus a non-empty `.kmod`; a metadata or file error aborts the
operation and leaves the previous index untouched. `modules check` additionally
validates the installed kernel directory and the module ABI. An empty module tree produces
an empty index.

### Transaction action

The policy action `module-index` now calls the same implementation after a
committed transaction. It does not run `depmod`, `modprobe` or any other
external command. The result (`ok`, module count, path and whether the file
changed) is stored in the journal entry for the transaction and printed as
`:: policy: action module-index ...`. An action failure never rolls back an
already committed transaction.

## Versioned `linux` dependencies

`kavrion-kernel` provides `linux` without a version. A request such as
`linux>=6.0` is therefore not satisfiable by the provider. xpm diagnoses this
before the resolver:

- **Explicit request** (`xpm install 'linux>=6.0'`): fails with a policy error
  that names the provider and suggests either
  `--assume-installed linux=<version>` or `--force` to install a real Arch
  Linux kernel.
- **Direct dependency of an explicit package** (for example `nvidia-open`
  declaring `depends=('linux>=6.0')`): fails with an error that names the
  declaring package instead of returning the generic
  `Unsolvable(Conflict ...)` message.
- `--assume-installed linux=6.12.1` satisfies the constraint without
  installing Linux.
- `--force` permits a real `linux` package and records the override as usual.

Only direct dependencies of the packages named on the command line are
diagnosed before solving. Versioned `linux` constraints declared by deeper
transitive dependencies remain subject to the resolver's generic conflict;
the policy cannot always name the declaring package without walking the full
dependency graph.

## Limitations

- The module index is consolidated, not one `modules.dep` per kernel version.
  Consumers must filter by the `kernel` column.
- `modules check` does not verify signatures, ELF structure, relocations or
  symbol imports; it validates packaging metadata and the recorded kernel
  ABI only.
- `kavrion profile` on the live root requires root. With `--root` the target
  file is written under the root and no privilege check is needed.
- `module-index` covers the files that are already installed when the action
  runs. The default policy declares the action for `kavrion-module-*`, so
  installing, upgrading or removing a module package triggers it
  automatically; a custom policy must declare it or run
  `xpm kavrion modules index`.
- The policy action never executes external commands and never loads modules
  into the running kernel.
