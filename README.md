<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg" />
    <img src="assets/logo.svg" width="560" alt="yui 結 — target-as-truth dotfiles manager" />
  </picture>
</p>

<p align="center">
  <b>結 — edit your live configs, the source repo updates itself.</b>
</p>

<p align="center">
  <a href="https://crates.io/crates/yui-cli"><img src="https://img.shields.io/crates/v/yui-cli.svg" alt="crates.io"/></a>
  <a href="https://github.com/yukimemi/yui/actions/workflows/ci.yml"><img src="https://github.com/yukimemi/yui/actions/workflows/ci.yml/badge.svg" alt="CI"/></a>
  <a href="./LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="License: MIT"/></a>
  <a href="https://deepwiki.com/yukimemi/yui"><img src="https://deepwiki.com/badge.svg" alt="Ask DeepWiki"/></a>
  <a href="https://codewiki.google/github.com/yukimemi/yui"><img src="https://img.shields.io/badge/View-Code_Wiki-4285F4?logo=google" alt="View Code Wiki"/></a>
</p>

`yui` flips the chezmoi flow: instead of editing your source repo and
running `apply` to push changes out to `~`, you edit `~` directly and
the source follows automatically. The two sides share a backing inode
(hardlink / junction / symlink), so an app's write to the target *is*
a write to source.

It exists to fix three chezmoi pain points the author hit running
chezmoi for years:

1. **The edit-source-then-apply tax** — every config tweak became a
   two-step ceremony.
2. **Source ↔ target drift** — apps overwrite the target directly,
   and the user finds out at the next `chezmoi diff`.
3. **Untracked new files** — apps that create new files inside a
   managed directory aren't visible to chezmoi unless you remember
   to `chezmoi add` them.

## How it works

Your dotfiles repo is a normal directory tree. `yui apply` walks it
and links each file/directory into its target location:

| platform | files | directories |
|----------|-------|-------------|
| Linux / macOS | symlink | symlink |
| Windows (default) | **hardlink** | **junction** |
| Windows (opt-in) | symlink | symlink (Developer Mode / admin) |

The Windows defaults are deliberate: hardlinks and junctions both
work without elevated permissions and survive most editors' "atomic
save" rename trick. When that trick *does* break the hardlink, the
**absorb classifier** notices on the next `apply` / `status`:

```
target's file-id == source's file-id?            → InSync
content identical, different file-id?            → RelinkOnly
target newer + content differs?                  → AutoAbsorb (target wins)
source newer + content differs?                  → NeedsConfirm (anomaly)
target missing?                                  → Restore
```

`AutoAbsorb` backs source up under `$DOTFILES/.yui/backup/` and
copies target's content into source before relinking — your local
edit is preserved, even when an editor saved over the link.

For directories the same target-wins merge applies: target's files
land in source (overwriting on conflict), source-only scaffolding
(like `.yuilink` markers) survives, and the dir is then re-exposed
via a platform-appropriate link back to source — junction on
Windows, symlink on Unix/macOS, or whatever the configured `dir_mode`
resolves to. Non-regular entries inside the target — junctions,
symlinks, device files — are skipped with a warning since following
them safely is ill-defined.

Per-file content collisions inside the merge run through the same
absorb classifier the file-level path uses: identical content is a
no-op, target-newer copies through (AutoAbsorb), and source-newer +
diff defers to `[absorb] on_anomaly` (skip / force / ask). The
marker is consent for the *whole-tree* merge, but a single file
where the source side is newer is still a real anomaly worth
surfacing.

A whole-directory absorb is ordered for crash safety, which matters
once the tree is a real `~/.config`. The target is moved aside with a
single same-volume rename, the link goes up immediately, and only then
does the slow work — merging content into source, deleting the moved
tree — run against the staged copy. So the expensive steps happen
while the live path already resolves to source: pull the power in the
middle and you are left with a working target plus a
`<target>.yui-absorb.<timestamp>` directory beside it, never a
half-deleted config dir.

That leftover is also its own retry plan — the name says what is still
owed, so no journal file is involved. The next `apply` sweeps it
before doing anything else: `.yui-absorb.` trees are merged into
source and then removed (they may hold the only copy of a target-side
edit), `.yui-discard.` trees are removed unread (their content already
reached `$DOTFILES/.yui/backup/` before the rename). Recovery runs
ahead of the classifier on purpose — a relinked target reads `InSync`,
so classification alone would walk right past the leftover. If the
rename itself is refused — a file held open inside the tree on
Windows, say — `yui` stops that operation and leaves the live target
unchanged. Close the applications using it and retry. There is no
in-place deletion fallback. If link creation fails after staging,
`yui` restores the original target when its path is still absent.
If restoration is blocked, it keeps the staged tree and reports its
path for recovery. Restoration uses an atomic no-replace rename, so a
concurrent destination is never overwritten. On retry, staging is
consumed only after the live target resolves to source; an unrelated
target blocks recovery without changing source or the staged tree.

## Install

Install the latest pre-built release without Rust, Git, a package manager,
or administrator privileges.

**macOS (Apple Silicon) / Linux (x86_64)**

```sh
curl -fsSL https://raw.githubusercontent.com/yukimemi/yui/main/install.sh | sh
```

Installs to `~/.local/bin/yui`. If that directory is not already on your
`PATH`, the installer prints the command to add it. For sh/bash/zsh:

```sh
export PATH="$HOME/.local/bin:$PATH"
```

Add that line to your shell's startup file to keep it across sessions.
For fish, run `fish_add_path "$HOME/.local/bin"` instead.
The installer does not modify Unix shell configuration.

**Windows (x86_64, PowerShell 5.1+)**

```powershell
irm https://raw.githubusercontent.com/yukimemi/yui/main/install.ps1 | iex
```

On older Windows/.NET installations, if fetching the script fails with a
TLS error, enable TLS 1.2 in PowerShell first, then rerun the command:

```powershell
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
```

Installs to `%LOCALAPPDATA%\yui\bin\yui.exe` and adds that directory to
your user `PATH` and the current PowerShell session. Other terminals need
to be reopened to pick up the updated `PATH`. Close any running `yui`
before reinstalling on Windows.
Existing user `PATH` entries, including `%VAR%` references, are preserved.
The Windows release download times out after five minutes; retry if it fails.

Both installers download and check the binary before replacing an
existing installation. To inspect the scripts before running them, open
[`install.sh`](install.sh) or [`install.ps1`](install.ps1).

**Build from source (requires Rust)**

```sh
cargo install yui-cli
```

Pre-built binaries for Linux x86_64, Windows x86_64, and macOS
Apple Silicon are attached to every
[GitHub Release](https://github.com/yukimemi/yui/releases).
Intel Mac and Linux ARM64 are not supported by the one-line installers.

## Quick start

To bootstrap an existing repository (Git must be installed):

```sh
yui init owner/repo             # GitHub HTTPS shorthand → ~/dotfiles
# Explicit Git URLs and SSH SCP addresses also work:
yui init git@github.com:owner/repo.git --source ~/my-dotfiles
```

Clone-only initialization leaves the fetched configuration unchanged. `--source`
(or `YUI_SOURCE`) chooses the destination; otherwise repository initialization
uses `~/dotfiles`. Existing files, symlinks, and directories (even empty ones)
are refused unless the destination is the working tree root of a clone with a
matching `origin`. GitHub HTTPS and SSH origins are treated as the same repository.
Reusing a clone preserves local changes and does not fetch, pull, or reset it.
`--git-hooks` also works with cloning and preserves existing hooks.

For an encrypted repository, onboard in this order:

```sh
yui init owner/repo
cd ~/dotfiles                  # or the destination selected by --source
# Authenticate the vault CLI configured in config.toml:
# Bitwarden: bw login (if needed), then export BW_SESSION="$(bw unlock --raw)"
# 1Password: sign in using op signin (or configured desktop integration)
yui secret unlock              # retrieve the existing X25519 identity
yui apply
```

Initialization does not authenticate a vault or change secret storage. Use
`yui init owner/repo --apply` to run the usual apply workflow immediately when no
decryption key is needed or the configured identity is already available. Clone
failures never run apply. If apply fails, the initialized clone remains available
for correction and a later `yui apply`. A repository without `config.toml` can be
cloned, but needs configuration before applying.

To start a new source repository instead:

```sh
# Scaffold a source repo at the current directory and install git hooks.
yui init --git-hooks

# Edit $DOTFILES/config.toml to declare your mounts, then:
yui apply        # render templates + link targets + auto-absorb drift
yui list         # see every src→dst mapping at a glance
yui status       # check what drifted
yui doctor       # environment sanity check
```

Smallest useful `$DOTFILES/config.toml`:

```toml
[[mount.entry]]
src = "home"
dst = "~"          # ~ expands to $HOME / $USERPROFILE per OS

[[mount.entry]]
src  = "appdata"
dst  = "{{ env(name='APPDATA') }}"
when = "is_windows()"
```

Add files under `home/` and they'll link into `~`. Directory-level
linking — junction the whole directory as one unit, so files an app
creates inside it land back in source automatically — is declared with a
`[[link]]` entry, either centrally in `config.toml` or as a `.yuilink`
marker in the directory itself. See
[Explicit links (`[[link]]`)](#explicit-links-link).

Link *mechanism* is `[mount]`'s business:

```toml
[mount]
file_mode = "auto"   # auto | symlink | hardlink
dir_mode  = "auto"   # auto | symlink | junction
```

`auto` is symlink on Unix, hardlink (files) + junction (dirs) on
Windows — the pair that needs no Developer Mode or admin.

`src` is the path *to* yui's source for that mount; it accepts
relative paths (resolved against `$DOTFILES`), absolute paths, `~`
/ `~/...`, and Tera tags. So a private clone outside `$DOTFILES`
can participate as its own mount:

```toml
[[mount.entry]]
src = "~/.dotfiles-private/home"
dst = "~"
```

## Templates (`*.tera`)

Files ending in `.tera` are rendered with [Tera] before linking; the
output is a sibling file with the `.tera` suffix dropped. `yui` adds
the rendered file to a managed `# >>> yui rendered (auto-managed) <<<`
section of `.gitignore` so it doesn't get committed.

```
home/.gitconfig.tera   →  home/.gitconfig   →  ~/.gitconfig
```

Configs and templates share [teravars]' `system.os`, `system.arch`,
`system.host`, `system.user`, and `system.cwd` variables. Use
`is_windows()`, `is_linux()`, or `is_mac()` in Tera conditionals and
`when` expressions. Existing `yui.*` variables still work, including
`yui.source` (the dotfiles root). `env(name=…)` still returns an empty
string if the variable is unset and no default is given.

Your `[vars]` table is available as `vars.*`. Per-host overrides go in
`config.local.toml` (machine-local, gitignored), which `yui` loads after
`config.*.toml` so its values win.

[Tera]: https://keats.github.io/tera/
[teravars]: https://github.com/yukimemi/teravars

## Explicit links (`[[link]]`)

A `[[link]]` entry says "link *this* source path to *that* target". It
covers the two things mount entries can't express: a directory linked as
one unit, and a target outside the mount's dst root (`%LOCALAPPDATA%`,
`Documents/PowerShell`, …).

Entries live in either of two places, with the same schema:

| where | `src` | when to prefer it |
|-------|-------|-------------------|
| `$DOTFILES/config.toml` | **required**, relative to `$DOTFILES` | everything in one file; nothing extra in the tree, nothing extra visible from the target side |
| `<dir>/.yuilink` | optional, relative to the marker's dir; omitted = the marker's dir | the declaration travels with the directory — rename or delete it and the rule goes too |

```toml
# $DOTFILES/config.toml — central table
[[link]]
src = "home/.config/nvim"
dst = "{{ env(name='LOCALAPPDATA') }}/nvim"
when = "is_windows()"
```

```toml
# $DOTFILES/home/.config/nvim/.yuilink — same rule, declared in place
[[link]]
dst = "{{ env(name='LOCALAPPDATA') }}/nvim"
when = "is_windows()"
```

An empty `.yuilink` is shorthand for "link this dir at the mount's
natural dst" — the one thing the central table has no spelling for,
since it always names its `dst` explicitly.

`yui list` shows each link and which `when` would activate it.

### One source → many targets

Entries stack. Nothing stops the walker, so a whole `~/.config` can be
one junction while individual subdirs add extra dsts on top:

```toml
# $DOTFILES/home/.config/.yuilink — junction the whole .config dir
[[link]]
dst = "~/.config"
```

```toml
# $DOTFILES/home/.config/nvim/.yuilink — extra Windows-only dst
[[link]]
dst = "{{ env(name='LOCALAPPDATA') }}/nvim"
when = "is_windows()"
```

Both links land — the parent takes care of the natural placement, the
child adds its OS-specific alternate. Central entries join the same
stack; an entry that duplicates a marker exactly (same `src`, `dst` and
`when`) collapses into it instead of doubling the `list` / `status` rows.

### File-scoped entries

A `src` naming a file scopes the link to that file rather than its
directory. Useful for paths that don't follow `~/.config/<app>/`
conventions, like the PowerShell profile on Windows:

```toml
# $DOTFILES/home/.config/powershell/.yuilink
[[link]]
src = "Microsoft.PowerShell_profile.ps1"
dst = "{{ env(name='USERPROFILE') }}/Documents/PowerShell/Microsoft.PowerShell_profile.ps1"
when = "is_windows()"
```

File scope doesn't claim the directory, so the rest of it still falls
through to whatever placement an ancestor (or the parent mount)
provides.

### Per-entry `mode`

`[mount] file_mode` / `dir_mode` set the mechanism for the whole repo.
One entry can opt out with `mode`:

```toml
[[link]]
src = "home/.config/someapp"
dst = "~/.config/someapp"
mode = "symlink"        # this dir only; everything else stays junction
```

That matters on Windows, where flipping `dir_mode` globally means every
directory link needs Developer Mode or admin — a single app that refuses
to work through a junction shouldn't cost the other twenty links their
privilege-free default.

Legal values depend on what the entry links, and a mismatch is a config
error at declaration time rather than a surprise at link time:

| entry links | `mode` | default (`auto`) |
|---|---|---|
| a directory | `auto` \| `symlink` \| `junction` | symlink on Unix, junction on Windows |
| a file | `auto` \| `symlink` \| `hardlink` | symlink on Unix, hardlink on Windows |

`yui list` grows a `MODE` column as soon as any entry overrides, so the
odd one out is visible without reading the config.

### Rules for `src`

- Relative, and it has to stay inside its base: `..`, absolute paths and
  `.` are rejected. Subdirectories are fine (`src = "sub/profile.ps1"`).
- In a `.yuilink`, `src` names a **file**. Directory scope is what the
  marker itself means, so pointing one at a subdirectory is an error
  that tells you to put a marker there (or use the central table).
- A central `src` may name a file **or** a directory. Existence is
  checked when the walk reaches it, after `when` — `*.tera` output and
  `*.age` plaintext siblings don't exist until `apply` has run, so a
  load-time check would fail `list` / `status` on a fresh clone.
- A central entry whose directory lies outside every mount's subtree
  can't be reached by any walk. `apply` / `status` warn about it rather
  than linking nothing in silence.
- Markers are only read when the mount's strategy is `marker` (the
  default). Central entries are explicit instructions and apply under
  `per-file` too.

## Merging configs (`[[merge]]`)

For apps that write local machine state or trusted project paths into their main
configuration file (such as OpenAI Codex `config.toml` auto-saving `[projects]`),
linking the file directly would dirty or leak private state into your dotfiles.

Instead of creating a link, a `[[merge]]` entry deep-merges your base settings into
the live target file while preserving local changes and untracked keys.

```toml
# $DOTFILES/config.toml
[[merge]]
src = "home/.codex/config.base.toml"
dst = "~/.codex/config.toml"
ignore_keys = [
    "projects",
    "notify",
    "marketplaces.*",
]
```

The format follows the `src` extension: `.json` is merged as JSON, `.yml` /
`.yaml` as YAML, anything else as TOML. (YAML is new in 0.19: a TOML source
that happened to carry one of those extensions has to be renamed.) All go
through the same model, so `ignore_keys` / dot-notation behave identically
(e.g. `ignore_keys = ["trustedWorkspaces"]` for a JSON settings file,
`ignore_keys = ["skills.customDirectories"]` for a YAML one). JSON and YAML
caveats: `null` values and integers outside the `i64` range are unsupported —
such a target is skipped with a warning and reported as drift by `status` — an
empty target file is treated as an empty object, and keys are written sorted.
JSONC (comments / trailing commas) is unsupported. YAML also rejects non-string
keys, application tags (including local tags such as `!map`), binary values
(`!!binary`), duplicate keys, multiple documents and non-finite floats (such
as `.nan` and `.inf`). YAML files must be UTF-8; non-UTF-8 targets are left
untouched with a warning and reported as drift. A rewritten YAML file loses
its comments, anchors and quoting style.
Plain scalars are read by the YAML 1.2 core schema, and what it does not type
is text: `yes` / `no` / `on` / `off`, `1_000`, times such as `12:30`, dates
such as `2026-11-22`. Text that another reader could take for a boolean,
null, number or timestamp is written quoted, including when `apply` first
creates the target, so afterwards every reader sees a string — an application
that relied on YAML 1.1 typing for such a value (a PyYAML date, `yes` as
true) reads a string back once yui has rewritten its file. Three spellings
are rejected because no rewrite keeps their value for every reader: `<<`
merge keys, zero-padded integers such as `0755` (octal or decimal) and
binary literals such as `0b1010` (number or text). Quote them, or write the
number in decimal.

- **`apply`**: If the target is missing, creates it from `src`. If the target exists and has newer edits, automatically absorbs upstream changes first, then merges `src` onto the live target.
- **`absorb`**: Pulls new settings from the live target back into `src`, pruning any keys matching `ignore_keys` (supports dot notation and wildcards like `section.*`).
- **`status` & `diff`**: Reports `drift` when base settings diverge from the live target outside of `ignore_keys`.
- **`list`**: Shows merge entries with `mode: merge`.

## `.yuiignore` — exclude paths from being linked

A `$DOTFILES/.yuiignore` file (gitignore syntax) keeps matched paths
out of every yui flow — render skips them, list omits them, and apply
won't link them. Useful for editor lock-files, build artifacts, OS
junk like `.DS_Store`, and anything else that lives next to your real
config but shouldn't be propagated:

```gitignore
# $DOTFILES/.yuiignore
**/.DS_Store
**/lock.json
home/.config/nvim/lazy-lock.json     # exact path also works

# Exclude all of build/ except the one file we DO want linked
build/
!build/result.toml
```

Nested `.yuiignore` files inside subdirectories are honored too, with
the same rule-scoping semantics as `.gitignore`: deeper layers override
shallower ones, `!negation` re-includes paths, and rules apply only to
the subtree below the file. Put repo-wide rules at `$DOTFILES/.yuiignore`
and per-tree rules where they belong.

### `.gitignore` is honored too

Because yui is target-as-truth, your source tree *is* the live config —
so apps write runtime state (session logs, caches, credentials) straight
into it through the links. That state is already excluded from git, and
by default yui excludes it as well: every directory's `.gitignore` is
layered underneath its `.yuiignore` during the walk.

Without this, a tool that keeps a few hundred session files under
`~/.some-app/` would mint a hardlink per file and bury `yui status` in
noise it can do nothing about.

Two things to know:

- **`.yuiignore` wins.** It's checked first in each directory, so
  `!home/keep.log` re-includes a file that the sibling `.gitignore`
  excluded — the escape hatch for "git shouldn't track this, but yui
  should still link it".
- **yui's own generated files are exempt.** Rendered `.tera` output and
  decrypted `.age` plaintext are listed in the auto-managed block of
  `$DOTFILES/.gitignore` precisely *because* yui generates them. Lines
  between the `# >>> yui rendered … >>>` markers are skipped, so this
  can never stop apply from linking a file it just produced.

Opt out to restore `.yuiignore`-only walking:

```toml
[mount]
respect_gitignore = false
```

## Secrets (`*.age` — opt-in)

Files ending in `.age` are encrypted with [age]; on every `apply` the
ciphertext is decrypted to a sibling file without the suffix, exactly
like `*.tera` rendering. The plaintext sibling is added to the managed
`.gitignore` section so it never gets committed.

```
home/.ssh/id_ed25519.age   →  home/.ssh/id_ed25519   →  ~/.ssh/id_ed25519
       ↑ committed                  ↑ gitignored               ↑ linked
```

### Bootstrap

```sh
yui secret init        # generates ~/.config/yui/age.txt
                       # appends the public key to $DOTFILES/config.local.toml
yui secret encrypt home/.ssh/id_ed25519
                       # produces home/.ssh/id_ed25519.age, ready to commit
```

`config.toml` after `init`:

```toml
[secrets]
identity = "~/.config/yui/age.txt"          # picked up automatically
recipients = [
  "age1abc...",   # this machine's public key
  # add more entries to grant other machines access
]
```

The feature is **off** until `recipients` has at least one entry — old
repos without `[secrets]` keep behaving exactly as before.

### Multi-machine

age supports multiple recipients per file. To grant a new machine
access:

1. On the new machine: `yui secret init` → generates a per-machine key,
   appends its public key to `config.local.toml` `[secrets].recipients`.
   Move that public-key line to `config.toml` (the committed one) so
   other machines see it too.
2. On a machine that already has the secret: re-encrypt every `.age`
   so its recipient list includes the new public key. (For now: run
   `yui secret encrypt --force <path>` per file. A `yui secret reencrypt`
   helper is planned.)

### Rolling plaintext edits back in bulk

When you edited several decrypted plaintext siblings, `apply` stops with
a secret-drift error. Instead of one `yui secret encrypt --force <path>`
per file:

```sh
yui secret encrypt --drift --dry-run   # list what would be re-encrypted
yui secret encrypt --drift             # re-encrypt them, no --force needed
```

`--drift` takes no path and cannot be combined with `--rm-plaintext`.
It finds secrets with the same walk and drift test as `status` / `apply`,
and re-encrypts only plaintext siblings that differ from their `.age`
using the current `[secrets] recipients`. Unchanged secrets and `.age`
files without a plaintext sibling are untouched, and plaintext is never
deleted. Each `.age` is replaced atomically; the command prints
re-encrypted / skipped / failed counts and exits nonzero if any failed.
If any `.age` cannot be decrypted with your identity, the command aborts
before writing anything.

### Carrying the X25519 across machines (vault model)

`apply` only ever uses the plain X25519 secret at
`[secrets].identity` — no device prompts on the hot path. To
ferry that secret to a new machine, yui wraps a vault provider
of your choice (**Bitwarden** or **1Password**) so the same
auth you already use for that vault — master password, biometric,
passkey unlock in the web vault, SSO — gates the unlock here.

```toml
[secrets]
identity   = "~/.config/yui/age.txt"   # X25519 plain, gitignored
recipients = ["age1abc…"]              # X25519 publics for *.age files

[secrets.vault]
provider = "bitwarden"                 # or "1password"
```

The vault item is stored under the fixed name
`yui-x25519-identity` — yui doesn't expose a per-repo override
yet (no one's hit the multi-yui-tree-on-one-vault collision in
practice, so it's hardcoded).

#### Setup (once on the first machine)

```sh
yui secret init                # generates ~/.config/yui/age.txt
yui secret store               # pushes the file into the vault Secure Note
```

#### On each new machine

```sh
git clone <dotfiles>
# 1. Authenticate the vault CLI ONCE on this machine:
bw login && bw unlock          # Bitwarden — or `op signin` for 1Password
# 2. Pull the X25519 from the vault:
yui secret unlock              # writes ~/.config/yui/age.txt
yui apply                      # done
```

The vault CLI itself is the auth boundary — yui shells out to
`bw` / `op` and inherits whatever factor that CLI accepts.
Bitwarden's web vault supports passkey unlock; once you've used
your Pixel passkey to log into the BW web vault and the CLI
session is alive, `yui secret unlock` will quietly fetch the
X25519 with no further prompts.

#### Plugin recipients (advanced, unsupported)

`[secrets].recipients` accepts plugin-flavoured public keys
(`age1yubikey1…`, `age1fido2-hmac1…`, …) alongside the X25519
ones. yui doesn't ship first-class commands for plugin
identities — `apply` decrypts only with the X25519 in
`[secrets].identity` — but encrypting `*.age` files to
plugin-backed *recipients* works as long as the matching
`age-plugin-*` binary is on `$PATH`, so a YubiKey holder can
decrypt the same file via `age` directly without yui in the
loop. No support promises, but the path is open.

[age]: https://age-encryption.org/

## Hooks — run scripts around `apply`

Drop a script under `$DOTFILES/.yui/bin/` and reference it with a
`[[hook]]` entry. The script stays a normal executable (you can run
it directly without yui); yui just decides *when* to invoke it.

```toml
[[hook]]
name   = "brew-bundle"
script = ".yui/bin/brew-bundle.sh"
# Defaults: command="bash", args=["{{ script_path }}"], when_run="onchange", phase="post"
when   = "is_mac()"
```

Schema:

| field | required? | default | meaning |
|---|---|---|---|
| `name` | ✓ | — | unique identifier (state-tracking key, `yui hooks run <name>`) |
| `script` | ✓ | — | path to script, relative to `$DOTFILES` |
| `command` | | `"bash"` | Tera-templated interpreter |
| `args` | | `["{{ script_path }}"]` | Tera-templated each |
| `when_run` | | `"onchange"` | `once` \| `onchange` \| `every` |
| `phase` | | `"post"` | `pre` \| `post` (around `apply`) |
| `when` | | _always_ | optional Tera bool predicate |

`onchange` re-runs whenever the script's SHA-256 differs from the
last successful run. State is tracked in `$DOTFILES/.yui/state.json`
(gitignored — it's per-machine).

`command` and each `args` element are Tera-rendered with the standard
template context plus these extras for the script:
`script_path`, `script_dir`, `script_name`, `script_stem`,
`script_ext`. Example with a Deno script:

```toml
[[hook]]
name = "denops-build"
script = ".yui/bin/build.ts"
command = "deno"
args = ["run", "-A", "{{ script_path }}"]
when_run = "onchange"
phase = "post"
when = "not is_windows()"
```

Manual control:

```sh
yui hooks list                    # what's configured + last-run state
yui hooks run                     # run all hooks per their rules
yui hooks run brew-bundle         # run just this one (still honors `when`)
yui hooks run brew-bundle --force # bypass when_run state check
```

`apply` runs `pre` hooks before render/link and `post` hooks after
all linking. A failing hook stops `apply` immediately — fix the
script, then re-run.

Use `yui apply --skip-hooks` to apply dotfiles without running either
hook phase. This leaves hook run state unchanged, so the next normal
`apply` evaluates the hooks as usual.

## Anomalies and the `[absorb]` policy

When source AND target both diverge from each other, `yui` can't
auto-merge. It defers to your `[absorb] on_anomaly` setting:

```toml
[absorb]
auto              = true     # auto-absorb on any AutoAbsorb classification
require_clean_git = true     # treat dirty source as anomaly
on_anomaly        = "ask"    # "ask" | "skip" | "force"
```

- `ask` — on a TTY, render the diff and prompt y/N; off-TTY, skip
- `skip` — log a warning and leave both sides untouched
- `force` — treat the anomaly as auto-absorb anyway (target wins)

Need to absorb a single file regardless of policy? `yui absorb
<target-path>` does that — bypasses `auto`, `require_clean_git`, and
`on_anomaly` for an explicit user-initiated pull. If no `[[link]]`/
`.yuilink` declaration claims the target yet — or only the generic
`[[mount.entry]]` fallback does — pass `--to <SRC>` (a path relative
to `$DOTFILES`, e.g. `home/.config/magi`): yui creates that
directory, writes a `.yuilink` marker back to the target
(substituting a known env var like `%APPDATA%` / `$XDG_CONFIG_HOME`
for portability when the target falls under one), and absorbs into
it. `--to` only creates a *new* declaration — it refuses to run if a
*different*, more specific `[[link]]`/`.yuilink` declaration already
claims the target, so it can't silently redirect an existing
mapping.

## Commands

| | |
|---|---|
| `yui init [repo] [--git-hooks] [--apply]` | without `repo`, scaffold in cwd; with GitHub `owner/repo` or Git URL, clone to `~/dotfiles` (override with `--source` / `YUI_SOURCE`); `--apply` requires `repo` and applies after initialization |
| `yui apply [--dry-run] [--skip-hooks]` | render → link → auto-absorb |
| `yui render [--check] [--dry-run]` | template-only pass; `--check` fails on drift |
| `yui link [--dry-run]` | alias for apply (kept for muscle memory) |
| `yui list [--all] [--icons MODE] [--no-color]` | every src→dst mapping |
| `yui status [--icons MODE] [--no-color]` | drift overview, exits non-zero on any divergence |
| `yui diff [--icons MODE] [--no-color]` | unified diff of every drifted entry (link or render) |
| `yui absorb <target> [--to SRC] [--dry-run] [--yes]` | pull one target into source — prints diff, confirms (`--yes` to skip); `--to` declares a new `.yuilink` unless a more specific declaration already claims the target |
| `yui unlink <path>...` | tear down a specific link |
| `yui update [--dry-run]` | `git pull --ff-only` source repo, then re-apply |
| `yui unmanaged [--icons MODE] [--no-color]` | list source files no `[[mount.entry]]` claims |
| `yui doctor` | environment sanity check |
| `yui gc-backup [--older-than DUR] [--keep-last N] [--dry-run]` | survey or prune `.yui/backup/` snapshots |
| `yui hooks list` | show configured `[[hook]]` entries + last-run state |
| `yui hooks run [<name>] [--force]` | run hooks on demand (bypassing `when_run` with `--force`) |
| `yui secret <init\|encrypt\|store\|unlock>` | manage `*.age` secrets + the X25519 identity — see [Secrets](#secrets-age--opt-in) |
| `yui self-update [--check] [--yes] [--non-interactive]` | replace yui's own binary with the latest GitHub release (`--check` only reports; `--non-interactive` + `--yes` drives it from scripts) |
| `yui completion <shell>` | print shell completion (bash / zsh / fish / powershell / elvish) |

`--icons` accepts `unicode` (default), `nerd` (Nerd-Font glyphs),
`ascii` (CI-log-safe). The `[ui] icons = "..."` config key sets it
globally.

`gc-backup` with no rule surveys; `--older-than DUR` (`30d`, `2w`,
`12h`, `6mo`, `1y` — bare `m` is *minutes*, months are `mo`) and
`--keep-last N` are a retention policy, so **an
entry survives if either rule protects it** — `--older-than 30d
--keep-last 3` prunes anything over a month old except the three newest
snapshots of each target. Generation count is the axis age can't reach:
the snapshot that fills a disk is usually the freshest one, taken the
moment a large directory was first absorbed. `--keep-last 0` protects
nothing, which is the honest spelling for "purge".

### Background auto-update (`[ui] auto_update`)

After any command other than `self-update` / `completion`, yui can
keep itself current in the background. `[ui] auto_update` picks the
behavior:

| value | behavior |
| --- | --- |
| `"install"` *(default)* | Silently download + swap yui's own binary in the background. The running process keeps the old binary; the new version applies on the **next launch**. Prints one line (`✓ yui <version> installed in the background — restart to apply.`) only when an install actually happened. |
| `"notify"` | Hit GitHub and show a banner at exit if a newer release exists, but never install — you run `yui self-update` yourself. |
| `"off"` | Do nothing. |

The work runs at most once per `[ui] update_check_interval` (humantime
format, e.g. `"24h"` / `"1d"` / `"30m"`; default `24h`), is skipped
for dev builds, is serialized across concurrent processes, and stays
silent on any network / lock failure.

Set the `YUI_NO_AUTOUPDATE` environment variable (to anything other
than empty / `0` / `false`) to disable auto-update entirely — it takes
**precedence over the config**.

The boolean `[ui] auto_update_check` is a **deprecated alias** kept for
backward compatibility: `true` maps to `notify`, `false` maps to `off`.
An explicit `auto_update` always wins; using `auto_update_check` emits a
one-time migration warning.

## Status

Used in production for the author's own ~/dotfiles. Known gaps:

- no `yui secret reencrypt` yet — rotating the recipient list means
  running `yui secret encrypt --force <path>` per file for now
- the vault item name (`yui-x25519-identity`) is hardcoded — no
  per-repo override

## License

MIT
