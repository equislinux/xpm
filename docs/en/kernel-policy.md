# Kavrion Kernel Policy

xpm enforces the Kavrion kernel policy while resolving installations when the
system has opted into Kavrion. `kavrion-kernel-policy` is a data-only package:
it ships a TOML file that xpm parses, validates and applies. If the policy
cannot be loaded or validated in Kavrion mode, xpm fails closed.

## Opt-in activation (upstream requirement)

Kavrion integration is disabled by default. A generic xpm does not load the
policy, filter candidates, block `linux`, skip scriptlets or ALPM hooks, or run
Kavrion actions. That is the upstream behavior, and opt-in activation is a
requirement for xpm to ship as a generic package manager.

Detection uses the configured root (`root_dir`, `--root` or `--sysroot`) and
this precedence:

1. `XPM_KAVRION=1` forces Kavrion mode; `XPM_KAVRION=0` disables it even when
   a policy and profile exist. Any other value is a typed error.
2. `XPM_KERNEL_POLICY` or `XPM_KAVRION_PROFILE` is defined.
3. `<root>/etc/kavrion/profile` exists.
4. `<root>/usr/share/kavrion/kernel-policy/policy.toml` exists.

Kavrion profile activation comes from installing the policy package or
creating `/etc/kavrion/profile`. To explicitly disable it on a system that has
both, use `XPM_KAVRION=0`.

`xpm kavrion status` reports `enabled` and `activation` in `--json` and a
`Kavrion mode` line in text. When disabled, the embedded floor is shown as a
reference only (`built-in reference; not applied`) and is never used for a
transaction. The other `xpm kavrion` commands remain available as diagnostics
for the installed data.

## Files and profile

| Path | Purpose |
|------|---------|
| `/usr/share/kavrion/kernel-policy/policy.toml` | Default policy (`schema = 1`) |
| `/etc/kavrion/profile` | Active profile: `kavrion` (default) or `arch-compat` |
| `/etc/kavrion/kernel-policy.d/*.toml` | Local overlays, applied in lexicographic order |

Overlays can add rules, hook filters and actions. They cannot remove the
built-in safety floor or weaken `deny` rules.

For tests and isolated environments, xpm also reads `XPM_KERNEL_POLICY`,
`XPM_KERNEL_POLICY_DIR` and `XPM_KAVRION_PROFILE`. Production systems use the
paths above. `XPM_KERNEL_POLICY` and `XPM_KAVRION_PROFILE` also enable Kavrion
mode when defined; `XPM_KAVRION` overrides both.

## How `xpm install` applies the policy

With Kavrion mode enabled:

1. **Explicit requests** are checked before resolution. Known Arch kernels
   (`linux`, `linux-lts`, `linux-zen`, `linux-hardened`, ...) are rejected with
   a message that names `kavrion-kernel`.
2. **Candidates** blocked by policy are removed from the resolver pool before
   group expansion and solving, so a blocked `linux` cannot win over
   `kavrion-kernel` through `provides`.
3. **The resolved plan** is checked again. `require` rules ensure a kernel
   provider is present, `deny` rules abort the transaction, and `warn` rules
   are printed. Exceptions such as `linux-firmware`, `linux-firmware-*` and
   `linux-api-headers` remain installable.
4. **`--force`** overrides `block` rules for that transaction and emits a
   warning. It never overrides `deny` rules or signature verification.
5. **`upgrade`** applies the same candidate filtering and plan checks.
   Upgrading `kavrion-kernel` remains allowed; upgrading `linux` or another
   blocked kernel fails unless `--force` is given. Replacements that would
   remove a `protect` package also require `--force`.
6. **`remove`** checks `protect` and `deny` rules for every package in the
   removal plan, including recursive/cascade targets. A protected package
   needs `--force`; `deny` always aborts.

```bash
xpm install kavrion-kernel          # Provider; no Arch kernel
xpm install nvidia-open --print     # Resolves linux through kavrion-kernel
xpm install linux --force           # Allowed, with a warning
```

When Kavrion mode is enabled and `kavrion-kernel-policy` is not installed,
xpm applies an embedded floor that still blocks the known Arch kernels. Only
`--force` overrides that floor; a corrupt policy (`schema = 2`, invalid rules,
unknown profile) aborts the command. With Kavrion mode disabled no floor is
loaded: `linux` is a normal package.

## Transaction enforcement

With Kavrion mode enabled, the policy is also attached to `install`,
`upgrade` and `remove` transactions, not only to install planning. With the
mode disabled none of these layers apply:

- **Scriptlets**: a package matching `[hooks].skip_scriptlets` does not run
  its `.INSTALL` functions even with `scriptlet_mode = "auto"`. xpm prints
  `:: policy: scriptlet skipped for <package>`. An explicit
  `--scriptlets require` wins over the policy skip and is logged as an
  override.
- **ALPM hooks**: before executing a hook, xpm checks its matched targets
  against `[hooks].deny_targets` and the `Exec` command against
  `[hooks].deny_commands`. A denied hook is skipped with
  `:: policy: ALPM hook <name> skipped: <reason>`. Kernel hooks and the
  `mkinitcpio`, `depmod` and `pacman` commands listed in the policy are never
  executed.
- **Actions**: after the commit, xpm consults `[[actions]]` for every package
  and operation. `kernel-sync` runs `x kernel sync` when `x` is in `PATH` or
  `/usr/bin/x` exists; a missing `x` only warns. `policy-reload` re-loads and
  validates the active policy without running commands. `module-index`
  regenerates `/usr/lib/kavrion/modules/modules.dep` atomically (see
  [Kavrion integration](kavrion-integration.md)). `boot-sync` is validated but
  not implemented yet and only warns. Unknown actions are rejected by the
  validator.
- **Journal**: each executed, skipped or failed action is recorded in the
  transaction journal (`actions`: package, action, operation, result). Use
  `xpm history --json` to inspect it. Action failures never roll back a
  committed transaction. Transactions run with `--force` also record a
  `forced` array with `package`, `operation` and the reason `policy --force`,
  written before the filesystem changes. That array is only written when a
  policy is active; in generic mode `--force` keeps its previous meaning.

## Profiles

- `kavrion` — supported path: Arch repositories are not the kernel source and
  the Kavrion provider satisfies `linux`.
- `arch-compat` — Arch userland with the same kernel policy. Header handling
  follows the policy (`linux_headers = "deny-unless-forced"`).

In Kavrion mode the profile is read from `/etc/kavrion/profile`;
`XPM_KAVRION_PROFILE` takes precedence for testing. With the mode disabled the
profile is not consulted for transactions.

## Current limitations

- `xpm upgrade --force` keeps its existing meaning of forcing reinstallation
  of up-to-date packages in addition to overriding policy blocks; expect a
  larger transaction when using it only to allow a blocked kernel.
- Upgrading a protected package normally is allowed; only a replacement that
  removes it is checked against `protect`.
- A versioned request or direct dependency on `linux` (for example
  `linux>=6`) fails with a policy diagnostic before solving: the provider only
  advertises `linux` without a version. Use `--assume-installed linux=<version>`
  to satisfy it or `--force` to install a real Arch kernel. Versioned
  constraints declared by deeper transitive dependencies still surface as
  generic resolver conflicts.
- Actions run with the host `x` (PATH or `/usr/bin/x`). For a non-`/`
  `--root`, xpm passes `X_KERNEL_KAVRION_DIR`, `X_KERNEL_ESP_DIR` and
  `X_KERNEL_SYNC_ALLOW_NONROOT=1` so the host tool targets the destination
  tree; generation state still depends on the `x` tooling. Actions cannot
  roll back a commit that already succeeded.
