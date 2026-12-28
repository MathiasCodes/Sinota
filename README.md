# Sinota

Sinota is a keyboard-first terminal outliner and note workspace.
It stores your data as plain Markdown files.

## What Sinota Focuses On

- Fast block-based editing in the terminal
- Locally stored notes in plain Markdown
- Journal (single day and stream view)
- Links, backlinks, tags, and task status support
- Optional Git status and actions
- Configurable key bindings and visual settings

## Alpha Status and Limitations

Sinota is an experimental pre-1.0 **Alpha**. Expect rough edges.

- No stability promise: behaviour, key bindings and configuration can change
  between 0.x releases.
- Keep backups or put your workspace under version control (for example Git).
  This matters most for Markdown files that were not written by Sinota (see
  [Markdown Files Not Written by Sinota](#markdown-files-not-written-by-sinota)).
- The application version (`0.N.P`) is independent of the workspace data
  format version (currently `1`, see
  [`docs/markdown-format.md`](docs/markdown-format.md)).
- Sinota does not auto-update. Install each new release yourself.

## Why?

I wanted a keyboard-first outliner with a journal view, and I wanted my data
stored only locally as plain Markdown files. I like working in the terminal,
so I wrote Sinota to find out how far I can come with that. I use it for my
personal and professional notes.

## Developed with AI

Sinota is developed with the help of AI coding agents (code and documentation).
I decide how Sinota should behave; the agreed behaviour is recorded in the
specifications in [`spec/`](spec/). AI agents implement and review changes against
them, following [`AGENTS.md`](AGENTS.md).

Development started in Dec 2025 in a private repository. I moved development to this public repository with Sinota version 0.189.0.

## Supported Platforms and Terminals

- Linux x64 and Windows x64 are the supported platforms. Prebuilt binaries
  exist for these two only. CI builds and tests both.
- Other platforms (for example macOS) are not tested or supported. Building
  from source may work.
- Use a terminal with UTF-8 support. On Windows, use Windows Terminal.
- Terminals differ in which key combinations they pass to applications. Run
  `sinota --key-debug` to see what your terminal sends (see
  [Configuration](#configuration)).

## Installation

### Prebuilt binaries (GitHub releases)

1. Open the repository's **Releases** page and pick a version.
2. Download the package for your platform:
   - Windows x64: `sinota-<version>-x86_64-pc-windows-msvc.zip`
   - Linux x64: `sinota-<version>-x86_64-unknown-linux-gnu.tar.gz`
3. Optionally verify it against `SHA256SUMS` from the same release.
4. Extract it. The archive contains the `sinota` executable (`sinota.exe` on
   Windows), `README.md` and `LICENSE`.
5. Run it from a terminal.

Windows (Windows Terminal, in the extracted folder):

```powershell
.\sinota.exe
```

Linux:

```bash
tar -xzf sinota-<version>-x86_64-unknown-linux-gnu.tar.gz
./sinota
```

Alternatively, `install-tool` from
[release-tools](https://github.com/MathiasCodes/release-tools) downloads,
verifies and installs the latest release to `~/.local/bin` and updates it
later:

```bash
./install-tool.sh MathiasCodes/Sinota
```

The binaries are not signed. Windows may warn about an unrecognised
application.

Version numbers are `MAJOR.N.PATCH`, where `N` is the number of the
development initiative. Unlike strict Semantic Versioning, `N` is not reset
when MAJOR increases.

The Linux binary is built on the GitHub `ubuntu-24.04` runner. It needs a
system OpenSSL 3 (`libssl.so.3`) and glibc 2.39 or newer (source: Ubuntu 24.04
ships glibc 2.39). Older distributions may not start the binary; build from
source instead.

### Build from source

Requirements:

- Rust 1.92 or newer (`rust-version` in `Cargo.toml`)
- Optional for Linux Wayland clipboard reliability: `wl-clipboard`

```bash
cargo build --release
cargo run --release
```

To inspect how your terminal reports key combinations to Sinota:

```bash
cargo run --release -- --key-debug
```

See `SETUP.md` for repository checks.

## Quick Start

1. Start Sinota.
2. On the first run, choose the folder for your first workspace in the
   workspace dialog. Sinota creates nothing before you confirm a path.
3. Create or open pages and start writing.
4. Use Quick Open to jump between pages.
5. Use Select/Edit modes for navigation vs. text editing.

A workspace is a normal folder. Pages are Markdown files in `pages/`, journal
days are files in `journals/`, and Sinota keeps its own metadata in `.sinota/`
(including `.sinota/workspace.toml`, the data format marker). Opening a
workspace without the marker adds it without changing any page. A workspace
that a newer Sinota marked with a newer format is refused with a message and
nothing is written to it.

## Data and Storage

- Notes are stored as Markdown files in Sinota's own block format. The
  format is described in [`docs/markdown-format.md`](docs/markdown-format.md).
- Journal pages are regular Markdown files with date-based naming
  (`journals/YYYY_MM_DD.md`).
- Sinota keeps no database. Your files are the source of truth.
- Unsaved text is kept for recovery after a crash in `.sinota/recovery/` of the workspace.
  While the workspace cannot be written, for example because its drive is disconnected, it
  is kept in `~/.local/state/sinota/recovery/` (Windows:
  `%LOCALAPPDATA%\sinota\recovery\`) and recovered when you open the workspace again.

### Markdown Files Not Written by Sinota

You can mount other Markdown directories into a workspace. Opening such a
file never rewrites it, but the files stay writable: the next save re-writes a
page in Sinota's native format. Constructs outside that format (for example
YAML frontmatter, leading headings, tilde code fences, `*` or `+` lists) can
be normalised, restructured or lost on save, and the Alpha does not warn
about it. Keep mounted foreign Markdown under version control or backed up.
Details and observed behaviour are in `docs/markdown-format.md`, section 8.

### Editing Files Outside Sinota

Sinota polls for external changes. If a page has unsaved changes in Sinota and
its file also changed on disk (or was deleted), Sinota never overwrites the
external version. It saves your local version as a new page named
`<page name> (conflict YYYY-MM-DD HHMM)` next to the original, loads the disk
version and tells you. The same happens if you create a page whose file already
exists. There is no merge view; compare and merge the two pages yourself.

If the changed file cannot be loaded, for example because it is not valid UTF-8 or
has an alias of another page, Sinota tells you the reason. Your text stays in the
page and is kept for recovery, but the page is not saved. Sinota writes the copy
once the file can be loaded, or when you quit or switch the workspace.

Moving a page to another workspace is refused while its file holds a change made
outside Sinota that is not loaded yet. Known limit in the Alpha: the move does not
check the target workspace's format marker.

### Deleting Pages

By default, deleting a page moves its file to the system trash. If the trash
is unavailable or fails, the delete is aborted. Only the explicit
`hard_delete` strategy (`strategy = "hard_delete"` under
`[persistence.delete]` in `config.toml`) deletes permanently.

### Cross-Platform Restrictions

- Page names cannot contain `\ : * ? " < > |`. A page name whose part before
  the first `.` is a Windows-reserved device name (`CON`, `PRN`, `AUX`, `NUL`,
  `COM1`-`COM9`, `LPT1`-`LPT9`, any case) is rejected on every platform, so
  workspaces stay portable between Linux and Windows. Sinota reports this when
  you create or rename a page.
- `/` in a page name is a namespace separator and is stored in the file name
  as `%2F`.
- Terminal paste (bracketed paste) does not work on Windows. Use the Sinota
  paste key bindings there (`Alt+V`; `Ctrl+V` is claimed by Windows
  Terminal).

## Configuration

Sinota supports configuration for behavior and visuals.

- Main config file:
  - Linux/macOS: `~/.config/sinota/config.toml`
  - Windows: `%APPDATA%\\sinota\\config.toml`
- Keymap config file:
  - Linux/macOS: `~/.config/sinota/keymap.toml`
  - Windows: `%APPDATA%\\sinota\\keymap.toml`
- Theme config file:
  - Linux/macOS: `~/.config/sinota/<theme file>`
  - Windows: `%APPDATA%\\sinota\\<theme file>`

The active theme file is selected in `config.toml`:

```toml
[theme]
file = "theme.toml"
```

`theme.file` accepts only a file name in the Sinota config directory, not a path.

Examples:

- `config.example.toml`
- `keymap.example.toml`
- `themes/theme.example.toml`
- `themes/theme.orange-yellow.toml`
- `themes/theme.slate-sky.toml`

Key bindings are configurable via a separate `keymap.toml` file.
The format is command-centric: configure `[commands.<command_id>]` and assign
one or more `keys = [...]` per command.

Example:

```toml
[keymap]
disable_defaults = false

[commands.open_quick_open]
keys = ["Ctrl+P", "Space p"]

[commands.open_help]
keys = ["F1", "?"]

[commands.follow_link]
keys = ["Enter", "l"]
when = { mode = ["select"], has_link = true }
```

Notes:

- `disable_defaults = false` keeps the built-in standard keymap active.
- `disable_defaults = true` disables all built-in key assignments.
- Configured `keys = [...]` replace the built-in keys of that command in the
  matching context.
- Sinota is an Alpha, so compatibility with the older
  `base` / `[[bindings]]` keymap format is intentionally not preserved.

See `keymap.example.toml` for a fuller example and current command IDs.
This README intentionally does not list every command or default shortcut.
See `COMMANDS.md` for a full keymap command reference.

If a shortcut behaves differently in your terminal, run `sinota --key-debug`.
It prints the raw event, Sinota's normalized key, and the `keymap.toml` token
you can reuse in `keys = [...]`.

## Git Integration

If your workspace is a Git repository, Sinota can show Git status and run common Git actions from within the app.
Configuration is available in `config.toml`.

## Clipboard and Images

Sinota supports clipboard paste for text and images.
Pasted images are saved to the configured assets directory and inserted as Markdown image references.

On Linux/Wayland, installing `wl-clipboard` is recommended for the most reliable clipboard behavior.

## Feedback and Security

Bug reports and suggestions are welcome as GitHub issues; see
`CONTRIBUTING.md`. Report security vulnerabilities privately as described in
`SECURITY.md`.

## License

MIT License. See `LICENSE`.
