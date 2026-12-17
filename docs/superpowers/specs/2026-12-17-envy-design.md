# Envy — Design Specification

**Date:** 2026-12-17  
**Visual Design:** [docs/envy.pen](../../envy.pen)  
**Stack:** Rust (2024 edition), GPUI, `gpui-kit = "1.0.0"`

---

## 1. Purpose & Scope

**Envy** is a minimal, modern, black-and-white dark-themed desktop application for managing `.env*` environment files across all repositories and project directories on a user's machine.

### Core Capabilities
- **Deep Directory Scanning & Refresh:** Scans configured root directories (default `~`) on launch and on demand via a **Refresh** button, respecting a `.gitignore`-style ignore file and propagating updated variable references to `.env*` files on disk.
- **Project-Grouped Navigation:** Groups discovered `.env*` files by project (nearest `.git` root, or immediate parent folder if not a git repository) in a collapsible, searchable sidebar.
- **File Lifecycle Management:** Create new `.env*` files inside any project, rename existing `.env*` files, and delete `.env*` files with confirmation.
- **Variable References (`$VAR_NAME`):** Any variable value can reference another variable (e.g. `DB_SECRET = $COMMON_DB_SECRET`). Envy remembers the reference expression in app metadata while writing the **resolved concrete value** to the `.env*` file on disk. Saving or clicking **Refresh** re-scans directories and propagates updated reference values into all referencing `.env*` files.
- **Cross-Project Transfer:** Copy or move any key-value pair from one project's `.env*` file to another project's `.env*` file.
- **Explicit Save, Undo/Redo & Version History:**
  - `Cmd+S` saves changes to disk and records a version snapshot.
  - `Cmd+Z` undoes edits; `Cmd+R` redoes edits.
  - Per-file persistent **Version History** drawer to inspect and restore any previous saved snapshot.

---

## 2. Visual Design System

Defined in [docs/envy.pen](../../envy.pen) using a strict monochrome dark palette:

| Token | Hex | Usage |
|---|---|---|
| `bg-app` | `#09090B` | Main editor & app canvas |
| `bg-surface` | `#111113` | Topbar, sidebar, history drawer, inputs |
| `bg-elevated` | `#18181B` | Active file row, current draft card, active tab |
| `bg-hover` | `#202024` | Hover states |
| `border-subtle` | `#27272A` | 1px hairlines, input borders, dividers |
| `border-strong` | `#3F3F46` | Active borders, modal outlines |
| `text-primary` | `#FAFAFA` | Primary labels, keys, revealed values |
| `text-secondary` | `#A1A1AA` | Inactive file names, secondary buttons |
| `text-muted` | `#71717A` | Paths, shortcuts, column headers, masked dots |
| `accent-white` | `#FFFFFF` | Primary CTA (`Save ⌘S`, `Save & Rescan`), dirty dot |
| `accent-ink` | `#09090B` | Text on `accent-white` buttons |
| `danger` | `#EF4444` | Delete action icons & destructive confirm button |
| `danger-bg` | `#1C1012` | Subtle red tint for delete icon button background |
| `danger-border` | `#451A1E` | Subtle red border for delete icon button |

**Typography:** UI sans (`Inter` / system sans) for headings, buttons, and labels; monospace (`Geist Mono` / system mono) for `.env*` filenames, keys, values, paths, ignore patterns, and keyboard shortcuts.

---

## 3. Architecture & Module Boundaries

The crate is organized into focused, independently testable core modules plus a GPUI UI layer:

### 3.1 `settings` (`src/settings.rs`)
Manages persistent app configuration and the `.gitignore`-format ignore file.
- **Config directory:** `~/.config/envy/` (via `dirs::config_dir()` or `$HOME/.config/envy`).
- **`settings.json`:**
  - `scan_roots: Vec<PathBuf>` (default: `[~]`)
  - `scan_on_launch: bool` (default: `true`)
- **`.envyignore`:** Plain text file using standard `.gitignore` syntax (globs, trailing `/` for directories, `!` negation, `#` comments).
  - Default patterns on first launch:
    ```gitignore
    node_modules/
    target/
    .git/
    dist/
    build/
    .next/
    Library/
    .Trash/
    *.bak
    ```
- **API:** `SettingsStore::load()`, `SettingsStore::save()`, `SettingsStore::load_ignore_text()`, `SettingsStore::save_ignore_text()`.

### 3.2 `scanner` (`src/scanner.rs`)
Performs deep directory traversal off the UI thread.
- **Traversal:** Uses `ignore::WalkBuilder` (or `walkdir` + `ignore::gitignore::Gitignore`) configured with `.envyignore` patterns so ignored directories (e.g. `node_modules/`, `target/`, `Library/`) are pruned without descending into them.
- **File Matching:** Matches files whose filename starts with `.env` (e.g. `.env`, `.env.local`, `.env.production`, `.env.test`), excluding `.envyignore` or directories.
- **Project Grouping:** For each discovered `.env*` file, walks ancestors up to the scan root looking for a `.git` directory/file.
  - If found, the project root is that `.git` parent directory and the project name is its folder name.
  - Otherwise, the project root is the `.env*` file's parent directory.
- **Output:** `Vec<ProjectGroup>` sorted alphabetically by project name, with `.env*` files sorted alphabetically within each project.

### 3.3 `env_file` (`src/env_file.rs`)
Parses and serializes `.env*` files while preserving comments and formatting.
- **Data Model:**
  - `EnvLine::Pair { id: u64, key: String, value: String, quote: QuoteStyle }`
  - `EnvLine::Comment(String)`
  - `EnvLine::Blank`
  - `EnvDocument { path: PathBuf, lines: Vec<EnvLine> }`
- **Parser:** Handles `KEY=VALUE`, `export KEY=VALUE`, single/double-quoted values, inline `#` comments on unquoted values, and empty values.
- **Editor Operations:** Returns/mutates indexed `EnvPair` views (`key`, `value`, `masked: bool`) while keeping `Comment` and `Blank` lines intact when serializing back to `.env` format.
- **File Operations:** `create_env_file(dir, filename)`, `rename_env_file(old_path, new_filename)`, `delete_env_file(path)` with validation (filename must start with `.env`, no path separators, no overwriting existing files).

### 3.4 `history` (`src/history.rs`)
Handles in-memory Undo/Redo and persistent per-file Version History.
- **Undo / Redo (`UndoStack` per open file):**
  - Stores `Vec<Vec<EnvLine>>` states + `cursor: usize`.
  - `push(state, summary)` truncates any redo tail and appends.
  - `undo()` (`Cmd+Z`) steps `cursor` back; `redo()` (`Cmd+R`) steps `cursor` forward.
- **Persistent Version History (`HistoryStore`):**
  - Stored under `~/.config/envy/history/<blake3-or-sha256-of-path>.json`.
  - Each `VersionEntry` stores `id`, `timestamp` (UTC/local), `summary` (e.g. `"Edited STRIPE_SECRET"`, `"Added REDIS_URL"`, `"Initial scan snapshot"`), and `content: String` (full serialized `.env` text).
  - Recorded on initial load (if no history exists yet) and on every `Cmd+S` save (or restore).
  - Restoring a version loads its parsed lines into the active editor as a new undoable edit (or saves/marks dirty so the user can review and `Cmd+S`, or restores directly with an undo entry).

### 3.5 `references` (`src/references.rs`)
Manages symbolic variable references (`$VAR_NAME`) while keeping `.env*` files on disk standard and concrete.
- **Persistence:** `~/.config/envy/references.json` maps `(file_path, key)` → `reference_expr` (e.g. `"$COMMON_DB_SECRET"`).
- **Resolution & Literal Fallback:** Resolves `$VAR_NAME` (and `${VAR_NAME}`) by checking:
  1. Variables in the same `.env*` file, then
  2. Variables across other scanned `.env*` files in the workspace.
  - **Literal fallback:** If a `$...` value does **not** match any known variable in the workspace (e.g. a bcrypt hash `$2y$10$...` or literal `$foo`), it is treated as a plain literal value rather than a reference.
  - Guards against circular references (`A -> B -> A`) with a clear error/warning.
- **Autocomplete Dropdown:** Typing `$` inside any Value input opens a keyboard-navigable autocomplete dropdown (`↑`/`↓`, `Enter` to insert, `Esc` to dismiss) listing matching variables and their source (`project / .env`).
- **Disk Sync & Refresh:**
  - When a file is saved (`Cmd+S`), any referencing keys write their **resolved concrete value** to the `.env*` file on disk, while the app UI continues to display `$COMMON_DB_SECRET` with a `ref` badge.
  - Clicking **Refresh** in the topbar re-scans all configured roots AND re-evaluates all stored references, updating any `.env*` files on disk whose resolved values changed (and recording a Version History snapshot for each updated file).

### 3.6 `ui` (`src/ui/`)
GPUI + `gpui-kit` workspace implementing the three-pane design from `docs/envy.pen`:
- **`AppState` / `WorkspaceView`:** Owns scanned `Vec<ProjectGroup>`, open `EditorBuffer`s (keyed by `PathBuf` so unsaved edits and undo stacks persist when switching files), active file selection, search query, and active modal/drawer state.
- **Keyboard Bindings:**
  - `Cmd+S`: Save active `.env*` file & append version snapshot.
  - `Cmd+Z`: Undo in active file.
  - `Cmd+R`: Redo in active file.
  - `Cmd+K`: Focus sidebar filter input.
- **Views:**
  - `Topbar`: `envy` wordmark, root summary, **Refresh** button (re-scans directories and updates all `$VAR` reference values on disk), **History** drawer toggle, **Settings** button.
  - `Sidebar`: Filter input (`⌘K`), collapsible project sections with `+` (create `.env*` file), `.env*` file rows with dirty dot (`•`) and inline `Rename` / `Delete` icon buttons (shown on active/hovered rows), and scan status footer.
  - `EnvEditor`: Clean header (`project / .env`), `Undo ⌘Z`, `Redo ⌘R`, `+ Variable`, `Save ⌘S`, optional **Bulk Action Bar** when 1+ rows are checked (matching ghost icon buttons for `Copy`, `Move`, red `Delete`), scrollable rows with row selection checkboxes (plus header select-all), separate `Key` and `Value` inputs, and borderless ghost `gpui-kit` icon buttons for `Copy` (copies to clipboard + internal variable clipboard for `Cmd+V` paste), `Move` (opens Transfer Modal), and a **red** `Delete` icon button (triggers confirmation warning), plus footer showing full path, variable count, and dirty state.
  - `HistoryDrawer`: Git-diff style timeline of `VersionEntry` cards showing `+N -M` stats, color-coded `-` (red) / `+` (green) line diffs against the previous version, and a one-click **Restore** button.
  - `SettingsModal`: Scan roots list (`~` default, `+ Add Root`, remove), `Scan on launch` toggle, `.gitignore` ignore patterns editor, `Save & Rescan`.
  - `TransferModal`: `Move` / `Copy` segmented toggle, searchable target `project / .env*` list, executes single-variable or multi-variable transfer (removing from source if `Move`, appending/updating in target, marking affected buffers dirty or saving).
  - `FileModal` & `DeleteConfirmModal`: Lightweight prompt for **Create `.env*` file** / **Rename `.env*` file**, and a **Delete Confirmation Warning** modal for **every** destructive delete (single variable, bulk selected variables, or `.env*` file from disk) with `Cancel` and red `Delete` confirm button.

---

## 4. Error Handling & Edge Cases

- **Unreadable directories / permission errors** during `~` scan (e.g. macOS TCC-protected folders): silently skipped by the walker without aborting the scan; count of skipped/scanned files shown cleanly.
- **Unsaved changes on file delete/rename/rescan:** Warn or preserve dirty buffers in memory; renaming updates the buffer's `PathBuf` and migrates/preserves history key.
- **Duplicate keys in `.env`:** Preserved in order; editing a row updates that specific `EnvLine` by `id`.
- **Empty or malformed `.env` files:** Non-key lines are preserved as raw lines so data is never silently lost.

---

## 5. Testing Strategy

- **Unit tests** for `env_file` (parsing comments, quotes, `export`, round-trip serialization, create/rename/delete validation).
- **Unit tests** for `scanner` (`.gitignore` pattern matching, negation `!`, grouping by `.git` root vs parent dir).
- **Unit tests** for `history` (undo/redo cursor behavior, redo truncation on new edit, version snapshot persistence & restore).
- **Unit tests** for `settings` (default `~` root, `.envyignore` load/save).
- **Build & UI smoke verification:** `cargo test` and `cargo build` / `cargo run` on macOS.
