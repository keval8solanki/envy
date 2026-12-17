# Envy Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build **Envy**, a minimal black-and-white dark-themed macOS desktop app in Rust + GPUI + `gpui-kit = "1.0.0"` to scan, group, edit, transfer, version, and reference-sync `.env*` files across all repositories on disk.

**Architecture:** Clean separation between five independently tested core Rust modules (`settings`, `env_file`, `scanner`, `references`, `history`) and a GPUI + `gpui-kit` UI layer (`src/ui/`) implementing the three-pane workspace, git-diff history drawer, `$VAR` autocomplete, and modals designed in `docs/envy.pen`.

**Tech Stack:** Rust (2024 edition), `gpui-kit = "1.0.0"`, `ignore = "0.4"`, `serde` + `serde_json`, `chrono`, `sha2` + `hex`, `dirs`, `tempfile` (dev).

**Spec:** [docs/superpowers/specs/2026-12-17-envy-design.md](../specs/2026-12-17-envy-design.md)  
**Visual Design:** [docs/envy.pen](../../envy.pen)

---

## Global Constraints

- Dependency: `gpui-kit = "1.0.0"` (do not downgrade or replace with raw `gpui` alone).
- Strict monochrome dark palette (`#09090B` / `#111113` / `#18181B` / `#27272A` / `#FAFAFA`), with `#EF4444` reserved for delete icons/confirmations/diff deletions and `#22C55E` for diff additions.
- Default scan root is `~`, configurable in Settings, with `.gitignore`-syntax ignore file (`.envyignore`).
- Keybindings: `Cmd+S` (Save), `Cmd+Z` (Undo), `Cmd+R` (Redo), `Cmd+K` (Filter).
- Every destructive delete (single variable, bulk selected variables, or `.env*` file) requires confirmation via `DeleteConfirmModal`.
- Symbolic references (`$VAR_NAME`) are stored in app metadata while resolved concrete values are written to `.env*` files on disk; unknown `$...` strings fall back to literal values.

## Review Focus

- **Permission-denied directories under `~`:** Scanning `~` on macOS hits TCC-protected folders (`Library`, `.Trash`, etc.) — `scanner` must skip unreadable entries without aborting the scan.
- **Unquoted vs quoted `.env` values with `#` or `=`:** `env_file` must preserve `DATABASE_URL=postgres://u:p@h/db?sslmode=require` and `export FOO="bar # baz"` losslessly.
- **Bcrypt/literal `$` values (`$2y$10$...`):** `references` must treat `$...` that does not match any workspace variable as a literal value, never blanking or erroring.
- **Circular references (`A=$B`, `B=$A`):** `references` must detect cycles and return a cycle error instead of recursing infinitely.
- **Undo/Redo cursor truncation:** Making a new edit after `Cmd+Z` must discard the redo tail before pushing the new state so `Cmd+R` does not jump to stale states.

---

### Task 1: Project Dependencies & `settings` Module

**Files:**
- Modify: `Cargo.toml`
- Create: `src/settings.rs`

**Interfaces:**
- Produces:
  - `pub struct AppSettings { pub scan_roots: Vec<PathBuf>, pub scan_on_launch: bool }`
  - `pub struct SettingsStore { base_dir: PathBuf }`
  - `SettingsStore::new(base_dir: PathBuf) -> Self`
  - `SettingsStore::default_dir() -> PathBuf`
  - `SettingsStore::load_settings(&self) -> io::Result<AppSettings>`
  - `SettingsStore::save_settings(&self, settings: &AppSettings) -> io::Result<()>`
  - `SettingsStore::load_ignore_text(&self) -> io::Result<String>`
  - `SettingsStore::save_ignore_text(&self, text: &str) -> io::Result<()>`
  - `pub fn expand_tilde(path: &str) -> PathBuf`

- [ ] **Step 1: Add dependencies to `Cargo.toml`**

```toml
[package]
name = "envy"
version = "0.1.0"
edition = "2024"

[dependencies]
gpui-kit = "1.0.0"
ignore = "0.4"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
dirs = "6"
chrono = { version = "0.4", features = ["serde"] }
sha2 = "0.10"
hex = "0.4"

[dev-dependencies]
tempfile = "3"
```

- [ ] **Step 2: Write failing tests in `src/settings.rs`**

```rust
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::PathBuf;

pub const DEFAULT_IGNORE_PATTERNS: &str = "\
node_modules/
target/
.git/
dist/
build/
.next/
Library/
.Trash/
*.bak
";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppSettings {
    pub scan_roots: Vec<PathBuf>,
    pub scan_on_launch: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        Self {
            scan_roots: vec![home],
            scan_on_launch: true,
        }
    }
}

pub fn expand_tilde(raw: &str) -> PathBuf {
    todo!()
}

pub struct SettingsStore {
    base_dir: PathBuf,
}

impl SettingsStore {
    pub fn new(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    pub fn default_dir() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("envy")
    }

    pub fn load_settings(&self) -> io::Result<AppSettings> {
        todo!()
    }

    pub fn save_settings(&self, _settings: &AppSettings) -> io::Result<()> {
        todo!()
    }

    pub fn load_ignore_text(&self) -> io::Result<String> {
        todo!()
    }

    pub fn save_ignore_text(&self, _text: &str) -> io::Result<()> {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn loads_defaults_when_missing_and_roundtrips() {
        let dir = tempdir().unwrap();
        let store = SettingsStore::new(dir.path().to_path_buf());

        let loaded = store.load_settings().unwrap();
        assert!(loaded.scan_on_launch);
        assert!(!loaded.scan_roots.is_empty());

        let custom = AppSettings {
            scan_roots: vec![PathBuf::from("/tmp/projects")],
            scan_on_launch: false,
        };
        store.save_settings(&custom).unwrap();
        assert_eq!(store.load_settings().unwrap(), custom);
    }

    #[test]
    fn loads_default_ignore_and_roundtrips() {
        let dir = tempdir().unwrap();
        let store = SettingsStore::new(dir.path().to_path_buf());

        let ig = store.load_ignore_text().unwrap();
        assert!(ig.contains("node_modules/"));
        assert!(ig.contains("target/"));

        store.save_ignore_text("*.tmp\n!keep.tmp\n").unwrap();
        assert_eq!(store.load_ignore_text().unwrap(), "*.tmp\n!keep.tmp\n");
    }

    #[test]
    fn expands_tilde_prefix() {
        let home = dirs::home_dir().unwrap();
        assert_eq!(expand_tilde("~"), home);
        assert_eq!(expand_tilde("~/Projects"), home.join("Projects"));
        assert_eq!(expand_tilde("/var/log"), PathBuf::from("/var/log"));
    }
}
```

- [ ] **Step 3: Run `cargo test --lib settings` to verify it fails**

Run: `cargo test --lib settings`
Expected: FAIL with `not yet implemented`.

- [ ] **Step 4: Implement `settings.rs`**

```rust
pub fn expand_tilde(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        return dirs::home_dir().unwrap_or_else(|| PathBuf::from("~"));
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(trimmed)
}

impl SettingsStore {
    pub fn settings_path(&self) -> PathBuf {
        self.base_dir.join("settings.json")
    }

    pub fn ignore_path(&self) -> PathBuf {
        self.base_dir.join(".envyignore")
    }

    pub fn load_settings(&self) -> io::Result<AppSettings> {
        let path = self.settings_path();
        if !path.exists() {
            return Ok(AppSettings::default());
        }
        let raw = fs::read_to_string(path)?;
        serde_json::from_str(&raw).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }

    pub fn save_settings(&self, settings: &AppSettings) -> io::Result<()> {
        fs::create_dir_all(&self.base_dir)?;
        let json = serde_json::to_string_pretty(settings)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        fs::write(self.settings_path(), json)
    }

    pub fn load_ignore_text(&self) -> io::Result<String> {
        let path = self.ignore_path();
        if !path.exists() {
            return Ok(DEFAULT_IGNORE_PATTERNS.to_string());
        }
        fs::read_to_string(path)
    }

    pub fn save_ignore_text(&self, text: &str) -> io::Result<()> {
        fs::create_dir_all(&self.base_dir)?;
        fs::write(self.ignore_path(), text)
    }
}
```

- [ ] **Step 5: Run `cargo test --lib settings` and commit**

Run: `cargo test --lib settings`
Expected: PASS (3 passed).

```bash
git add Cargo.toml src/settings.rs
git commit -m "feat: add settings store and .envyignore configuration"
```

---

### Task 2: `env_file` Parser, Serializer & File Lifecycle

**Files:**
- Create: `src/env_file.rs`

**Interfaces:**
- Produces:
  - `pub enum QuoteStyle { None, Single, Double }`
  - `pub enum EnvLine { Pair { id: u64, key: String, value: String, quote: QuoteStyle, exported: bool }, Comment(String), Blank }`
  - `pub struct EnvDocument { pub path: PathBuf, pub lines: Vec<EnvLine> }`
  - `EnvDocument::parse(path: PathBuf, raw: &str) -> Self`
  - `EnvDocument::serialize(&self) -> String`
  - `EnvDocument::pairs(&self) -> Vec<(usize, u64, &str, &str)>`
  - `pub fn create_env_file(dir: &Path, filename: &str) -> io::Result<PathBuf>`
  - `pub fn rename_env_file(old_path: &Path, new_filename: &str) -> io::Result<PathBuf>`
  - `pub fn delete_env_file(path: &Path) -> io::Result<()>`

- [ ] **Step 1: Write failing tests in `src/env_file.rs`**

Test parsing comments, blank lines, `export`, single/double quotes, `=` inside values (`DATABASE_URL=postgres://u:p@h/db?sslmode=require`), round-trip serialization, and `create_env_file` / `rename_env_file` / `delete_env_file` validation (must start with `.env`, no `/`, no overwrite).

- [ ] **Step 2: Run `cargo test --lib env_file` to verify failure**

Run: `cargo test --lib env_file`
Expected: FAIL.

- [ ] **Step 3: Implement `src/env_file.rs`**

Implement lossless line-by-line parser, serializer, and validated file create/rename/delete helpers.

- [ ] **Step 4: Run `cargo test --lib env_file` and commit**

Run: `cargo test --lib env_file`
Expected: PASS.

```bash
git add src/env_file.rs
git commit -m "feat: add lossless .env parser, serializer, and file lifecycle ops"
```

---

### Task 3: `scanner` Module (Deep Directory Scan & Project Grouping)

**Files:**
- Create: `src/scanner.rs`

**Interfaces:**
- Consumes: `settings::AppSettings`
- Produces:
  - `pub struct EnvFileEntry { pub path: PathBuf, pub filename: String }`
  - `pub struct ProjectGroup { pub name: String, pub root: PathBuf, pub files: Vec<EnvFileEntry> }`
  - `pub struct ScanResult { pub projects: Vec<ProjectGroup>, pub total_files: usize, pub skipped_errors: usize }`
  - `pub fn scan_workspace(roots: &[PathBuf], ignore_patterns: &str) -> ScanResult`

- [ ] **Step 1: Write failing tests in `src/scanner.rs`**

Tests:
1. Discovers `.env`, `.env.local`, `.env.production` deeply across nested directories.
2. Groups `.env*` files by nearest `.git` ancestor (and falls back to parent directory if no `.git`).
3. Respects `.gitignore` patterns (`node_modules/`, `*.bak`, and `!important.env` negation).
4. Continues scanning when encountering unreadable entries without panicking.

- [ ] **Step 2: Run `cargo test --lib scanner` to verify failure**

Run: `cargo test --lib scanner`
Expected: FAIL.

- [ ] **Step 3: Implement `src/scanner.rs`**

Use `ignore::gitignore::GitignoreBuilder` with a temporary/in-memory pattern list (or `add_line(None, line)`) paired with `ignore::WalkBuilder` (`hidden(false)`, `git_ignore(false)`, `filter_entry` checking `gitignore.matched(entry.path(), entry.file_type().map(|t| t.is_dir()).unwrap_or(false)).is_ignore()`). Group discovered `.env*` files by walking ancestors up to the scan root for `.git`.

- [ ] **Step 4: Run `cargo test --lib scanner` and commit**

Run: `cargo test --lib scanner`
Expected: PASS.

```bash
git add src/scanner.rs
git commit -m "feat: add deep .env* scanner with .gitignore filtering and project grouping"
```

---

### Task 4: `references` Module (`$VAR_NAME` Resolution & Autocomplete Index)

**Files:**
- Create: `src/references.rs`

**Interfaces:**
- Consumes: `env_file::EnvDocument`, `scanner::ProjectGroup`
- Produces:
  - `pub struct ReferenceCandidate { pub var_name: String, pub source_label: String, pub resolved_value: String }`
  - `pub struct ReferenceStore { path: PathBuf, map: HashMap<PathBuf, HashMap<String, String>> }`
  - `ReferenceStore::load(base_dir: &Path) -> io::Result<Self>`
  - `ReferenceStore::save(&self) -> io::Result<()>`
  - `ReferenceStore::get(&self, file: &Path, key: &str) -> Option<&str>`
  - `ReferenceStore::set(&mut self, file: &Path, key: String, expr: String)`
  - `ReferenceStore::remove(&mut self, file: &Path, key: &str)`
  - `pub fn resolve_value(expr: &str, current_file: &Path, all_docs: &HashMap<PathBuf, EnvDocument>) -> Result<Option<String>, String>` (returns `Ok(Some(val))` when `$VAR` resolves, `Ok(None)` when literal fallback, `Err(msg)` on cycle)
  - `pub fn collect_candidates(query: &str, projects: &[ProjectGroup], docs: &HashMap<PathBuf, EnvDocument>) -> Vec<ReferenceCandidate>`
  - `pub fn propagate_references(refs: &ReferenceStore, docs: &mut HashMap<PathBuf, EnvDocument>) -> Vec<PathBuf>`

- [ ] **Step 1: Write failing tests in `src/references.rs`**

Tests:
1. Resolves `$COMMON_DB_SECRET` from same file first, then workspace `.env*` files.
2. Returns `Ok(None)` (literal fallback) for `$2y$10$bcrypt_hash` or `$UNKNOWN_LITERAL`.
3. Detects circular references (`A=$B`, `B=$A`) and returns `Err`.
4. `propagate_references` updates concrete values in referencing `EnvDocument`s and returns the list of modified `PathBuf`s.

- [ ] **Step 2: Run `cargo test --lib references` to verify failure**

Run: `cargo test --lib references`
Expected: FAIL.

- [ ] **Step 3: Implement `src/references.rs`**

Implement `ReferenceStore`, `resolve_value` with visited-set cycle detection, `collect_candidates` for `$` autocomplete, and `propagate_references`.

- [ ] **Step 4: Run `cargo test --lib references` and commit**

Run: `cargo test --lib references`
Expected: PASS.

```bash
git add src/references.rs
git commit -m "feat: add $VAR reference store, resolution, and propagation"
```

---

### Task 5: `history` Module (Undo/Redo Stack & Git-Diff Version History)

**Files:**
- Create: `src/history.rs`

**Interfaces:**
- Consumes: `env_file::EnvLine`
- Produces:
  - `pub struct UndoStack { states: Vec<Vec<EnvLine>>, cursor: usize }`
  - `UndoStack::new(initial: Vec<EnvLine>) -> Self`
  - `UndoStack::push(&mut self, state: Vec<EnvLine>)`
  - `UndoStack::undo(&mut self) -> Option<Vec<EnvLine>>` (`Cmd+Z`)
  - `UndoStack::redo(&mut self) -> Option<Vec<EnvLine>>` (`Cmd+R`)
  - `pub enum DiffOp { Add, Remove }`
  - `pub struct DiffLine { pub op: DiffOp, pub text: String }`
  - `pub struct VersionDiff { pub added: usize, pub removed: usize, pub lines: Vec<DiffLine> }`
  - `pub struct VersionEntry { pub id: String, pub timestamp: DateTime<Local>, pub content: String }`
  - `pub fn compute_diff(old_content: &str, new_content: &str) -> VersionDiff`
  - `pub struct HistoryStore { dir: PathBuf }`
  - `HistoryStore::load(&self, file_path: &Path) -> io::Result<Vec<VersionEntry>>`
  - `HistoryStore::append(&self, file_path: &Path, content: &str) -> io::Result<Vec<VersionEntry>>`

- [ ] **Step 1: Write failing tests in `src/history.rs`**

Tests:
1. `UndoStack`: push, undo, redo, and redo-tail truncation when pushing after undo.
2. `compute_diff`: produces accurate `+N -M` counts and `DiffLine`s for added, removed, and modified `.env` lines.
3. `HistoryStore`: appends and loads `VersionEntry` list per file path hash, skipping duplicate consecutive snapshots.

- [ ] **Step 2: Run `cargo test --lib history` to verify failure**

Run: `cargo test --lib history`
Expected: FAIL.

- [ ] **Step 3: Implement `src/history.rs`**

Implement `UndoStack`, `compute_diff` (LCS/line-diff over `.env` lines), and `HistoryStore` using `sha2` path hashing.

- [ ] **Step 4: Run `cargo test --lib history` and commit**

Run: `cargo test --lib history`
Expected: PASS.

```bash
git add src/history.rs
git commit -m "feat: add undo/redo stack and persistent git-diff version history"
```

---

### Task 6: GPUI + `gpui-kit` App Shell, Monochrome Theme & Keybindings

**Files:**
- Create: `src/ui/mod.rs`
- Create: `src/ui/theme.rs`
- Modify: `src/main.rs`

**Interfaces:**
- Consumes: `settings`, `env_file`, `scanner`, `references`, `history`
- Produces:
  - `WorkspaceView` GPUI root entity with `gpui_kit::Root`
  - Actions: `SaveFile` (`Cmd+S`), `UndoEdit` (`Cmd+Z`), `RedoEdit` (`Cmd+R`), `FocusFilter` (`Cmd+K`)
  - Background scan on launch (when `settings.scan_on_launch` is true) and **Refresh** action (re-scans + propagates `$VAR` references)

- [ ] **Step 1: Wire `src/main.rs` and `src/ui/theme.rs` + `src/ui/mod.rs`**

Initialize `gpui::Application`, `gpui_kit::init(cx)`, apply strict monochrome dark colors (`#09090B`, `#111113`, `#18181B`, `#27272A`, `#3F3F46`, `#FAFAFA`, `#EF4444`, `#22C55E`), bind `Cmd+S`, `Cmd+Z`, `Cmd+R`, `Cmd+K`, and render the three-pane shell (`Topbar`, `Sidebar`, `Center Editor`, collapsible `HistoryDrawer`).

- [ ] **Step 2: Verify compilation**

Run: `cargo check`
Expected: Compiles with 0 errors.

- [ ] **Step 3: Commit**

```bash
git add src/main.rs src/ui/mod.rs src/ui/theme.rs
git commit -m "feat: scaffold GPUI + gpui-kit app shell and monochrome theme"
```

---

### Task 7: Sidebar, Interactive Key-Value Editor, Multi-Select & `$VAR` Autocomplete

**Files:**
- Create: `src/ui/sidebar.rs`
- Create: `src/ui/editor.rs`

**Interfaces:**
- Consumes: `WorkspaceView` state in `src/ui/mod.rs`
- Produces:
  - `render_sidebar(...)` — Filter input (`⌘K`), collapsible project sections with `+` create `.env*` button, `.env*` file rows with dirty dot (`•`) and hover/active `Pencil` (Rename) + red `Trash` (Delete) `gpui-kit` icon buttons, scan status footer.
  - `render_editor(...)` — Clean header (`project / .env`, `Undo ⌘Z`, `Redo ⌘R`, `+ Variable`, `Save ⌘S`), Bulk Action Bar (when 1+ rows checked: ghost `Copy`, `Move`, red `Delete` icons), header select-all + row checkboxes, separate `Key` and `Value` `gpui-kit` inputs, `ref` badge, `$` autocomplete dropdown (`↑`/`↓`/`Enter`/`Esc`), ghost `Copy`/`Move`/red `Delete` icon buttons, footer with full path + count + dirty state.

- [ ] **Step 1: Implement `src/ui/sidebar.rs` and `src/ui/editor.rs`**
- [ ] **Step 2: Run `cargo check` and `cargo test`**

Run: `cargo test`
Expected: All unit tests pass and binary compiles cleanly.

- [ ] **Step 3: Commit**

```bash
git add src/ui/sidebar.rs src/ui/editor.rs
git commit -m "feat: implement project sidebar, key-value editor, multi-select, and $VAR autocomplete"
```

---

### Task 8: Git-Diff History Drawer & Modals (Settings, Transfer, File Prompt, Delete Confirmation)

**Files:**
- Create: `src/ui/history_drawer.rs`
- Create: `src/ui/modals.rs`

**Interfaces:**
- Consumes: `history::compute_diff`, `settings::SettingsStore`, `references::ReferenceStore`, `env_file::{create_env_file, rename_env_file, delete_env_file}`
- Produces:
  - `render_history_drawer(...)` — Shows unsaved draft diff + saved `VersionEntry` cards with `+N -M` stats, red `-` / green `+` diff lines, and **Restore** button.
  - `render_modals(...)`:
    - `SettingsModal`: Scan roots (`~` default, `+ Add Root`, remove), `Scan on launch` toggle, `.envyignore` multi-line editor, `Save & Rescan`.
    - `TransferModal`: `Move` / `Copy` toggle, target `project / .env*` list, single or bulk variable transfer.
    - `FileModal`: Create `.env*` file / Rename `.env*` file input prompt.
    - `DeleteConfirmModal`: Warning dialog for single variable, bulk selected variables, or `.env*` file deletion with `Cancel` and red `Delete` button.

- [ ] **Step 1: Implement `src/ui/history_drawer.rs` and `src/ui/modals.rs`**
- [ ] **Step 2: Run `cargo test` and `cargo build`**

Run: `cargo test && cargo build`
Expected: All tests pass and `target/debug/envy` builds cleanly.

- [ ] **Step 3: Commit**

```bash
git add src/ui/history_drawer.rs src/ui/modals.rs
git commit -m "feat: add git-diff history drawer and settings, transfer, file, and delete modals"
```
