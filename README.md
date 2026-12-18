<div align="center">
  <img src="assets/icon_export/Zntoc.png" alt="Envy App Icon" width="96" height="96" />
  <h1>Envy</h1>
  <p><strong>A fast, native macOS desktop manager for all your <code>.env</code> files.</strong></p>
  <p>
    <a href="https://github.com/keval8solanki/envy/releases/latest">Download Latest Release</a> •
    <a href="#features">Features</a> •
    <a href="#keyboard-shortcuts">Shortcuts</a> •
    <a href="#build-from-source">Build from Source</a>
  </p>
</div>

---

**Envy** discovers `.env` files across your local projects, groups them by repository, and gives you a clean, structured editor with cross-file variable references, local version history, and safe bulk operations—built natively in Rust with `gpui-kit`.

## Features

- **Automatic Workspace Discovery** — Scans your configured root directories in parallel (defaulting to `~`) and groups `.env` files by their Git repository root.
- **Include & Exclude Rules** — Ships with sensible defaults via `.envyinclude` (`.env`, `.env.*`) and `.envyignore` (`node_modules/`, `target/`, `.git/`, `dist/`, `build/`, `.next/`, etc.), customizable in Settings.
- **Format-Preserving Editor** — Edit keys and values in a structured table without losing comments, blank lines, quote styles (`'...'`, `"..."`, unquoted), or `export` prefixes.
- **Cross-File Variable References** — Type `$VAR` or `${VAR}` to reference variables from the current file or any other scanned `.env` file with live autocomplete. Envy resolves and writes the concrete values on save while remembering your reference expressions.
- **Local Version History & Diffs** — Every save creates a local snapshot. Open the History drawer to inspect line-by-line diffs and restore any previous version in one click.
- **Multi-Select & File Operations** — Select multiple variables to copy to clipboard, copy/move them to another `.env` file, or delete them in bulk. Create, rename, and delete `.env` files directly from the sidebar.
- **Built-in Updater** — Checks GitHub Releases for newer versions and downloads the latest `.dmg` directly from the app.

## Installation

### macOS App (Recommended)

1. Download **`Envy.dmg`** from the [latest GitHub release](https://github.com/keval8solanki/envy/releases/latest).
2. Open the `.dmg` and drag **Envy** into your **Applications** folder.

> **Requirements:** macOS 13.0 (Ventura) or later.

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `⌘K` | Focus search / filter |
| `⌘S` | Save active `.env` file |
| `⌘Z` | Undo last edit |
| `⌘R` | Redo edit |

## Configuration

Envy stores its local configuration, ignore/include patterns, reference mappings, and version snapshots in your system config directory (e.g. `~/Library/Application Support/envy` on macOS):

- `settings.json` — Scan root directories and launch scan preference
- `.envyinclude` — File patterns to discover (default: `.env`, `.env.*`)
- `.envyignore` — Directories and file patterns to skip during scans
- `references.json` — Saved `$VAR` / `${VAR}` reference expressions

## Build from Source

Make sure you have [Rust](https://www.rust-lang.org/tools/install) installed.

```bash
git clone https://github.com/keval8solanki/envy.git
cd envy

# Run in release mode
cargo run --release

# Run tests
cargo test
```

### Package macOS `.app` & `.dmg`

```bash
./scripts/package_macos.sh
```

This builds the release binary, generates `AppIcon.icns`, codesigns `dist/Envy.app`, and outputs `dist/Envy.dmg`.
