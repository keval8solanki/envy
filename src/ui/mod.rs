pub mod editor;
pub mod history_drawer;
pub mod modals;
pub mod sidebar;
pub mod theme;

use crate::env_file::{self, EnvDocument, EnvLine, QuoteStyle};
use crate::history::{HistoryStore, UndoStack, VersionEntry};
use crate::references::{self, ReferenceCandidate, ReferenceStore};
use crate::scanner::{self, ProjectGroup};
use crate::settings::{self, AppSettings, SettingsStore};
use crate::updater::{self, ReleaseInfo};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    App, AppContext, ClipboardItem, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyBinding, ParentElement, Render, StatefulInteractiveElement, Styled,
    Subscription, Window, actions, div, px,
};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use theme::EnvyColors;

actions!(envy, [SaveFile, UndoEdit, RedoEdit, FocusFilter]);

pub fn register_keybindings(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-s", SaveFile, None),
        KeyBinding::new("cmd-s", SaveFile, Some("Input")),
        KeyBinding::new("cmd-z", UndoEdit, None),
        KeyBinding::new("cmd-r", RedoEdit, None),
        KeyBinding::new("cmd-k", FocusFilter, None),
    ]);
}

pub struct RowInputs {
    pub line_id: u64,
    pub key_input: Entity<InputState>,
    pub val_input: Entity<InputState>,
    pub _subs: Vec<Subscription>,
}

pub struct EditorBuffer {
    pub doc: EnvDocument,
    pub undo: UndoStack,
    pub dirty: bool,
    pub selected_ids: HashSet<u64>,
    pub history: Vec<VersionEntry>,
    pub row_inputs: Vec<RowInputs>,
}

#[derive(Debug, Clone)]
pub enum DeleteTarget {
    SingleVar { line_id: u64, key: String },
    BulkVars { line_ids: Vec<u64> },
    EnvFile { path: PathBuf, filename: String },
}

#[derive(Debug, Clone)]
pub enum ActiveModal {
    None,
    Settings {
        roots_text: Vec<String>,
        scan_on_launch: bool,
    },
    Transfer {
        line_ids: Vec<u64>,
        is_move: bool,
        target_path: Option<PathBuf>,
    },
    CreateFile {
        project_root: PathBuf,
        project_name: String,
    },
    RenameFile {
        old_path: PathBuf,
        old_name: String,
    },
    DeleteConfirm(DeleteTarget),
}

pub struct AutocompleteState {
    pub line_id: u64,
    pub candidates: Vec<ReferenceCandidate>,
    pub selected_idx: usize,
}

pub enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available(ReleaseInfo),
    Downloading(String),
    ReadyToRestart(PathBuf),
    Error(String),
}

pub struct WorkspaceView {
    pub focus_handle: FocusHandle,
    pub settings_store: SettingsStore,
    pub config_dir: PathBuf,
    pub history_store: HistoryStore,
    pub ref_store: ReferenceStore,
    pub settings: AppSettings,
    pub ignore_text: String,
    pub include_text: String,
    pub projects: Vec<ProjectGroup>,
    pub collapsed_projects: HashSet<PathBuf>,
    pub buffers: HashMap<PathBuf, EditorBuffer>,
    pub active_file: Option<PathBuf>,
    pub hovered_file: Option<PathBuf>,
    pub show_history: bool,
    pub is_scanning: bool,
    pub last_refreshed_at: Option<chrono::DateTime<chrono::Local>>,
    pub update_state: UpdateState,
    pub status_message: Option<String>,
    pub total_files: usize,
    pub filter_input: Entity<InputState>,
    pub filter_query: String,
    pub modal: ActiveModal,
    pub modal_input: Entity<InputState>,
    pub settings_include_input: Entity<TextareaState>,
    pub settings_ignore_input: Entity<TextareaState>,
    pub settings_root_input: Entity<InputState>,
    pub autocomplete: Option<AutocompleteState>,
    pub copied_pairs: Vec<(String, String)>,
    pub _subs: Vec<Subscription>,
}

impl Focusable for WorkspaceView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl WorkspaceView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let base_dir = SettingsStore::default_dir();
        let settings_store = SettingsStore::new(base_dir.clone());
        let history_store = HistoryStore::new(&base_dir);
        let ref_store = ReferenceStore::load(&base_dir).unwrap_or_default();
        let settings = settings_store.load_settings().unwrap_or_default();
        let ignore_text = settings_store
            .load_ignore_text()
            .unwrap_or_else(|_| settings::DEFAULT_IGNORE_PATTERNS.to_string());
        let include_text = settings_store
            .load_include_text()
            .unwrap_or_else(|_| settings::DEFAULT_INCLUDE_PATTERNS.to_string());

        let filter_input = cx.new(|cx| InputState::new(window, cx).placeholder("Filter projects or keys..."));
        let modal_input = cx.new(|cx| InputState::new(window, cx).placeholder(".env.local"));
        let settings_include_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(4)
                .default_value(include_text.clone())
        });
        let settings_ignore_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(6)
                .default_value(ignore_text.clone())
        });
        let settings_root_input = cx.new(|cx| InputState::new(window, cx).placeholder("~/Projects"));

        let filter_sub = cx.subscribe(&filter_input, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.filter_query = input.read(cx).value().to_string();
                cx.notify();
            }
        });

        let cached = scanner::load_scan_cache(&base_dir);
        let (cached_projects, cached_refreshed) = match cached {
            Some(c) => (c.projects, c.last_refreshed_at),
            None => (Vec::new(), None),
        };
        let cached_total: usize = cached_projects.iter().map(|p| p.files.len()).sum();

        let mut view = Self {
            focus_handle: cx.focus_handle(),
            settings_store,
            config_dir: base_dir,
            history_store,
            ref_store,
            settings,
            ignore_text,
            include_text,
            projects: cached_projects,
            collapsed_projects: HashSet::new(),
            buffers: HashMap::new(),
            active_file: None,
            hovered_file: None,
            show_history: true,
            is_scanning: false,
            last_refreshed_at: cached_refreshed,
            update_state: UpdateState::Idle,
            status_message: None,
            total_files: cached_total,
            filter_input,
            filter_query: String::new(),
            modal: ActiveModal::None,
            modal_input,
            settings_include_input,
            settings_ignore_input,
            settings_root_input,
            autocomplete: None,
            copied_pairs: Vec::new(),
            _subs: vec![filter_sub],
        };

        // Immediately hydrate buffers from cached project list so previous data appears instantly
        if !view.projects.is_empty() {
            let projects_clone = view.projects.clone();
            for proj in &projects_clone {
                for f in &proj.files {
                    if let Ok(raw) = fs::read_to_string(&f.path) {
                        let doc = EnvDocument::parse(f.path.clone(), &raw);
                        let history = view.history_store.load(&f.path).unwrap_or_default();
                        let buf = view.build_buffer(doc, history, false, window, cx);
                        view.buffers.insert(f.path.clone(), buf);
                    }
                }
            }
            view.active_file = view
                .projects
                .first()
                .and_then(|p| p.files.first())
                .map(|f| f.path.clone());
        }

        if view.settings.scan_on_launch {
            view.refresh_workspace(window, cx);
        }

        view
    }

    pub fn refresh_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_scanning {
            return;
        }
        self.is_scanning = true;
        self.status_message = Some("Scanning directories...".into());
        cx.notify();

        let roots = self.settings.scan_roots.clone();
        let ignore_text = self.ignore_text.clone();
        let include_text = self.include_text.clone();
        let bg = cx.background_executor().clone();

        cx.spawn_in(window, async move |this, cx| {
            let scan = bg
                .spawn(async move { scanner::scan_workspace(&roots, &ignore_text, &include_text) })
                .await;
            let _ = this.update_in(cx, |view, window, cx| {
                view.apply_scan_result(scan, window, cx);
            });
        })
        .detach();
    }

    pub fn apply_scan_result(
        &mut self,
        scan: scanner::ScanResult,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.projects = scan.projects;
        self.total_files = scan.total_files;
        self.last_refreshed_at = Some(chrono::Local::now());
        scanner::save_scan_cache(&self.config_dir, &self.projects, self.last_refreshed_at);

        let mut docs_map: HashMap<PathBuf, EnvDocument> = HashMap::new();
        for proj in &self.projects {
            for f in &proj.files {
                let is_dirty = self.buffers.get(&f.path).map(|b| b.dirty).unwrap_or(false);
                if is_dirty {
                    if let Some(buf) = self.buffers.get(&f.path) {
                        docs_map.insert(f.path.clone(), buf.doc.clone());
                    }
                } else if let Ok(raw) = fs::read_to_string(&f.path) {
                    docs_map.insert(f.path.clone(), EnvDocument::parse(f.path.clone(), &raw));
                }
            }
        }

        let updated_paths = references::propagate_references(&self.ref_store, &mut docs_map);
        for p in &updated_paths {
            if let Some(doc) = docs_map.get(p) {
                let serialized = doc.serialize();
                if fs::write(p, &serialized).is_ok() {
                    let _ = self.history_store.append(p, &serialized);
                }
            }
        }

        for proj in &self.projects {
            for f in &proj.files {
                if let Some(doc) = docs_map.remove(&f.path) {
                    let history = self.history_store.load(&f.path).unwrap_or_default();
                    let was_dirty = self.buffers.get(&f.path).map(|b| b.dirty).unwrap_or(false);
                    if !was_dirty || updated_paths.contains(&f.path) {
                        let buf = self.build_buffer(doc, history, false, window, cx);
                        self.buffers.insert(f.path.clone(), buf);
                    }
                }
            }
        }

        if self.active_file.is_none()
            || !self
                .buffers
                .contains_key(self.active_file.as_ref().unwrap())
        {
            self.active_file = self
                .projects
                .first()
                .and_then(|p| p.files.first())
                .map(|f| f.path.clone());
        }

        self.is_scanning = false;
        self.status_message = if updated_paths.is_empty() {
            Some(format!("Scanned {} .env files", self.total_files))
        } else {
            Some(format!(
                "Refreshed {} files · updated {} reference(s)",
                self.total_files,
                updated_paths.len()
            ))
        };
        cx.notify();
    }

    pub fn create_file_instant(
        &mut self,
        project_root: &PathBuf,
        filename: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let new_path = env_file::create_env_file(project_root, filename).map_err(|e| e.to_string())?;
        let fname = new_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| filename.to_string());

        let doc = EnvDocument::parse(new_path.clone(), "");
        let buf = self.build_buffer(doc, Vec::new(), false, window, cx);
        self.buffers.insert(new_path.clone(), buf);

        if let Some(proj) = self.projects.iter_mut().find(|p| &p.root == project_root) {
            proj.files.push(scanner::EnvFileEntry {
                path: new_path.clone(),
                filename: fname,
            });
            proj.files
                .sort_by(|a, b| a.filename.cmp(&b.filename).then(a.path.cmp(&b.path)));
        }
        self.total_files = self.projects.iter().map(|p| p.files.len()).sum();
        self.active_file = Some(new_path);
        self.last_refreshed_at = Some(chrono::Local::now());
        scanner::save_scan_cache(&self.config_dir, &self.projects, self.last_refreshed_at);
        cx.notify();
        Ok(())
    }

    pub fn rename_file_instant(
        &mut self,
        old_path: &PathBuf,
        new_filename: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let new_path = env_file::rename_env_file(old_path, new_filename).map_err(|e| e.to_string())?;
        let fname = new_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| new_filename.to_string());

        self.ref_store.rename_file(old_path, &new_path);
        let _ = self.ref_store.save();

        if let Some(mut buf) = self.buffers.remove(old_path) {
            buf.doc.path = new_path.clone();
            self.buffers.insert(new_path.clone(), buf);
        }

        for proj in &mut self.projects {
            for f in &mut proj.files {
                if &f.path == old_path {
                    f.path = new_path.clone();
                    f.filename = fname.clone();
                }
            }
            proj.files
                .sort_by(|a, b| a.filename.cmp(&b.filename).then(a.path.cmp(&b.path)));
        }

        if self.active_file.as_ref() == Some(old_path) {
            self.active_file = Some(new_path);
        }
        self.last_refreshed_at = Some(chrono::Local::now());
        scanner::save_scan_cache(&self.config_dir, &self.projects, self.last_refreshed_at);
        cx.notify();
        Ok(())
    }

    pub fn build_buffer(
        &self,
        doc: EnvDocument,
        mut history: Vec<VersionEntry>,
        dirty: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> EditorBuffer {
        if history.is_empty() {
            let serialized = doc.serialize();
            if let Ok(h) = self.history_store.append(&doc.path, &serialized) {
                history = h;
            }
        }
        let undo = UndoStack::new(doc.lines.clone());
        let row_inputs = self.create_row_inputs(&doc, window, cx);
        EditorBuffer {
            doc,
            undo,
            dirty,
            selected_ids: HashSet::new(),
            history,
            row_inputs,
        }
    }

    pub fn create_row_inputs(
        &self,
        doc: &EnvDocument,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<RowInputs> {
        let mut out = Vec::new();
        for line in &doc.lines {
            if let EnvLine::Pair { id, key, value, .. } = line {
                let line_id = *id;
                let file_path = doc.path.clone();
                let display_val = self
                    .ref_store
                    .get(&file_path, key)
                    .map(str::to_string)
                    .unwrap_or_else(|| value.clone());

                let key_val = key.clone();
                let key_input = cx.new(|cx| InputState::new(window, cx).default_value(key_val));
                let val_input = cx.new(|cx| InputState::new(window, cx).default_value(display_val));

                let fp_k = file_path.clone();
                let sub_k = cx.subscribe(&key_input, move |this, input, ev: &InputEvent, cx| {
                    if matches!(ev, InputEvent::Change) {
                        let new_key = input.read(cx).value().to_string();
                        this.on_key_edited(&fp_k, line_id, new_key, cx);
                    }
                });

                let fp_v = file_path.clone();
                let sub_v = cx.subscribe(&val_input, move |this, input, ev: &InputEvent, cx| {
                    if matches!(ev, InputEvent::Change) {
                        let new_val = input.read(cx).value().to_string();
                        this.on_val_edited(&fp_v, line_id, new_val, cx);
                    }
                });

                out.push(RowInputs {
                    line_id,
                    key_input,
                    val_input,
                    _subs: vec![sub_k, sub_v],
                });
            }
        }
        out
    }

    pub fn sync_row_inputs(&mut self, file_path: &PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = self.buffers.get(file_path).map(|b| b.doc.clone()) else {
            return;
        };
        let new_inputs = self.create_row_inputs(&doc, window, cx);
        if let Some(buf) = self.buffers.get_mut(file_path) {
            buf.row_inputs = new_inputs;
        }
    }

    pub fn on_key_edited(&mut self, file_path: &PathBuf, line_id: u64, new_key: String, cx: &mut Context<Self>) {
        if let Some(buf) = self.buffers.get_mut(file_path) {
            for line in &mut buf.doc.lines {
                if let EnvLine::Pair { id, key, .. } = line {
                    if *id == line_id && *key != new_key {
                        *key = new_key;
                        buf.dirty = true;
                        let snapshot = buf.doc.lines.clone();
                        buf.undo.push(snapshot);
                        cx.notify();
                        break;
                    }
                }
            }
        }
    }

    pub fn on_val_edited(&mut self, file_path: &PathBuf, line_id: u64, new_val: String, cx: &mut Context<Self>) {
        let mut edited_key = None;
        if let Some(buf) = self.buffers.get_mut(file_path) {
            for line in &mut buf.doc.lines {
                if let EnvLine::Pair { id, key, value, .. } = line {
                    if *id == line_id {
                        edited_key = Some(key.clone());
                        if *value != new_val {
                            *value = new_val.clone();
                            buf.dirty = true;
                            let snapshot = buf.doc.lines.clone();
                            buf.undo.push(snapshot);
                        }
                        break;
                    }
                }
            }
        }

        if let Some(k) = edited_key {
            if new_val.starts_with('$') {
                let all_docs: HashMap<PathBuf, EnvDocument> = self
                    .buffers
                    .iter()
                    .map(|(p, b)| (p.clone(), b.doc.clone()))
                    .collect();
                let candidates = references::collect_candidates(&new_val, &self.projects, &all_docs);
                if !candidates.is_empty() {
                    self.autocomplete = Some(AutocompleteState {
                        line_id,
                        candidates,
                        selected_idx: 0,
                    });
                } else {
                    self.autocomplete = None;
                }
                if let Ok(Some(_)) = references::resolve_value_for_key(
                    &new_val,
                    file_path,
                    Some(&k),
                    &all_docs,
                    &self.ref_store,
                ) {
                    self.ref_store.set(file_path, k, new_val);
                } else {
                    self.ref_store.remove(file_path, &k);
                }
            } else {
                self.autocomplete = None;
                self.ref_store.remove(file_path, &k);
            }
        }
        cx.notify();
    }

    pub fn apply_autocomplete(&mut self, var_name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file_path) = self.active_file.clone() else { return; };
        let Some(ac) = self.autocomplete.take() else { return; };
        let expr = format!("${var_name}");

        if let Some(buf) = self.buffers.get_mut(&file_path) {
            for r in &buf.row_inputs {
                if r.line_id == ac.line_id {
                    r.val_input.update(cx, |input, cx| {
                        input.set_value(expr.clone(), window, cx);
                    });
                    break;
                }
            }
            for line in &mut buf.doc.lines {
                if let EnvLine::Pair { id, key, value, .. } = line {
                    if *id == ac.line_id {
                        *value = expr.clone();
                        self.ref_store.set(&file_path, key.clone(), expr.clone());
                        buf.dirty = true;
                        let snapshot = buf.doc.lines.clone();
                        buf.undo.push(snapshot);
                        break;
                    }
                }
            }
        }
        cx.notify();
    }

    pub fn save_active_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file_path) = self.active_file.clone() else { return; };

        // Sync directly from InputState entities so no typed keystroke is ever missed
        let live_pairs: Vec<(u64, String, String)> = if let Some(buf) = self.buffers.get(&file_path) {
            buf.row_inputs
                .iter()
                .map(|r| {
                    (
                        r.line_id,
                        r.key_input.read(cx).value().to_string(),
                        r.val_input.read(cx).value().to_string(),
                    )
                })
                .collect()
        } else {
            Vec::new()
        };

        if let Some(buf) = self.buffers.get_mut(&file_path) {
            for (lid, k, v) in &live_pairs {
                for line in &mut buf.doc.lines {
                    if let EnvLine::Pair { id, key, value, .. } = line {
                        if id == lid {
                            *key = k.clone();
                            *value = v.clone();
                            break;
                        }
                    }
                }
            }
        }

        // Refetch latest disk contents for non-dirty workspace files so references
        // always resolve against the most up-to-date values on disk.
        let mut all_docs: HashMap<PathBuf, EnvDocument> = HashMap::new();
        for (p, b) in &self.buffers {
            if p != &file_path && !b.dirty {
                if let Ok(raw) = fs::read_to_string(p) {
                    all_docs.insert(p.clone(), EnvDocument::parse(p.clone(), &raw));
                    continue;
                }
            }
            all_docs.insert(p.clone(), b.doc.clone());
        }

        for (_, k, v) in &live_pairs {
            if v.starts_with('$') {
                if let Ok(Some(_)) = references::resolve_value_for_key(
                    v,
                    &file_path,
                    Some(k),
                    &all_docs,
                    &self.ref_store,
                ) {
                    self.ref_store.set(&file_path, k.clone(), v.clone());
                } else {
                    self.ref_store.remove(&file_path, k);
                }
            } else {
                self.ref_store.remove(&file_path, k);
            }
        }

        if let Some(buf) = self.buffers.get_mut(&file_path) {
            let mut disk_doc = buf.doc.clone();
            for line in &mut disk_doc.lines {
                if let EnvLine::Pair { key, value, .. } = line {
                    if let Some(expr) = self.ref_store.get(&file_path, key) {
                        if let Ok(Some(resolved)) = references::resolve_value_for_key(
                            expr,
                            &file_path,
                            Some(key),
                            &all_docs,
                            &self.ref_store,
                        ) {
                            *value = resolved;
                        }
                    }
                }
            }
            let content = disk_doc.serialize();
            if let Err(e) = fs::write(&file_path, &content) {
                self.status_message = Some(format!("Save failed: {e}"));
                cx.notify();
                return;
            }
            // Keep buf.doc synced with the resolved disk content while val_input keeps showing $REF
            buf.doc = disk_doc;
            let _ = self.ref_store.save();
            if let Ok(hist) = self.history_store.append(&file_path, &content) {
                buf.history = hist;
            }
            buf.dirty = false;
            self.status_message = Some(format!("Saved {}", file_path.display()));
        }

        // Also propagate any updated references across other workspace files
        let mut docs_map: HashMap<PathBuf, EnvDocument> = self
            .buffers
            .iter()
            .map(|(p, b)| (p.clone(), b.doc.clone()))
            .collect();
        let propagated = references::propagate_references(&self.ref_store, &mut docs_map);
        for p in propagated {
            if p != file_path {
                if let Some(d) = docs_map.get(&p) {
                    let s = d.serialize();
                    if fs::write(&p, &s).is_ok() {
                        let _ = self.history_store.append(&p, &s);
                        let h = self.history_store.load(&p).unwrap_or_default();
                        let b = self.build_buffer(d.clone(), h, false, window, cx);
                        self.buffers.insert(p, b);
                    }
                }
            }
        }
        cx.notify();
    }

    pub fn undo_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file_path) = self.active_file.clone() else { return; };
        let prev = self.buffers.get_mut(&file_path).and_then(|b| b.undo.undo());
        if let Some(lines) = prev {
            if let Some(buf) = self.buffers.get_mut(&file_path) {
                buf.doc.lines = lines;
                buf.dirty = true;
            }
            self.sync_row_inputs(&file_path, window, cx);
            cx.notify();
        }
    }

    pub fn redo_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file_path) = self.active_file.clone() else { return; };
        let next = self.buffers.get_mut(&file_path).and_then(|b| b.undo.redo());
        if let Some(lines) = next {
            if let Some(buf) = self.buffers.get_mut(&file_path) {
                buf.doc.lines = lines;
                buf.dirty = true;
            }
            self.sync_row_inputs(&file_path, window, cx);
            cx.notify();
        }
    }

    pub fn add_variable(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file_path) = self.active_file.clone() else { return; };
        if let Some(buf) = self.buffers.get_mut(&file_path) {
            buf.doc.lines.push(EnvLine::Pair {
                id: env_file::next_id(),
                key: String::new(),
                value: String::new(),
                quote: QuoteStyle::None,
                exported: false,
            });
            buf.dirty = true;
            let snapshot = buf.doc.lines.clone();
            buf.undo.push(snapshot);
        }
        self.sync_row_inputs(&file_path, window, cx);
        cx.notify();
    }

    pub fn copy_pairs_to_clipboard(&mut self, line_ids: &[u64], cx: &mut Context<Self>) {
        let Some(file_path) = self.active_file.as_ref() else { return; };
        let Some(buf) = self.buffers.get(file_path) else { return; };
        let id_set: HashSet<u64> = line_ids.iter().copied().collect();
        let mut pairs = Vec::new();
        let mut text_lines = Vec::new();
        for line in &buf.doc.lines {
            if let EnvLine::Pair { id, key, value, .. } = line {
                if id_set.contains(id) {
                    pairs.push((key.clone(), value.clone()));
                    text_lines.push(format!("{key}={value}"));
                }
            }
        }
        if !text_lines.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text_lines.join("\n")));
            self.copied_pairs = pairs;
            self.status_message = Some(format!("Copied {} variable(s)", text_lines.len()));
            cx.notify();
        }
    }

    pub fn execute_delete(&mut self, target: DeleteTarget, window: &mut Window, cx: &mut Context<Self>) {
        match target {
            DeleteTarget::SingleVar { line_id, .. } => {
                if let Some(file_path) = self.active_file.clone() {
                    if let Some(buf) = self.buffers.get_mut(&file_path) {
                        buf.doc.lines.retain(|l| !matches!(l, EnvLine::Pair { id, .. } if *id == line_id));
                        buf.selected_ids.remove(&line_id);
                        buf.dirty = true;
                        let snap = buf.doc.lines.clone();
                        buf.undo.push(snap);
                    }
                    self.sync_row_inputs(&file_path, window, cx);
                }
            }
            DeleteTarget::BulkVars { line_ids } => {
                if let Some(file_path) = self.active_file.clone() {
                    let set: HashSet<u64> = line_ids.into_iter().collect();
                    if let Some(buf) = self.buffers.get_mut(&file_path) {
                        buf.doc.lines.retain(|l| !matches!(l, EnvLine::Pair { id, .. } if set.contains(id)));
                        buf.selected_ids.clear();
                        buf.dirty = true;
                        let snap = buf.doc.lines.clone();
                        buf.undo.push(snap);
                    }
                    self.sync_row_inputs(&file_path, window, cx);
                }
            }
            DeleteTarget::EnvFile { path, .. } => {
                if let Err(e) = env_file::delete_env_file(&path) {
                    self.status_message = Some(format!("Delete failed: {e}"));
                } else {
                    self.buffers.remove(&path);
                    self.ref_store.remove_file(&path);
                    let _ = self.ref_store.save();
                    for proj in &mut self.projects {
                        proj.files.retain(|f| f.path != path);
                    }
                    self.projects.retain(|p| !p.files.is_empty());
                    self.total_files = self.projects.iter().map(|p| p.files.len()).sum();
                    if self.active_file.as_ref() == Some(&path) {
                        self.active_file = self
                            .projects
                            .first()
                            .and_then(|p| p.files.first())
                            .map(|f| f.path.clone());
                    }
                    self.last_refreshed_at = Some(chrono::Local::now());
        scanner::save_scan_cache(&self.config_dir, &self.projects, self.last_refreshed_at);
                }
            }
        }
        self.modal = ActiveModal::None;
        cx.notify();
    }

    pub fn check_for_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.update_state, UpdateState::Checking | UpdateState::Downloading(_)) {
            return;
        }
        self.update_state = UpdateState::Checking;
        cx.notify();

        let bg = cx.background_executor().clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = bg.spawn(async move { updater::check_for_update() }).await;
            let _ = this.update_in(cx, |view, _, cx| {
                view.update_state = match res {
                    Ok(Some(info)) => UpdateState::Available(info),
                    Ok(None) => UpdateState::UpToDate,
                    Err(e) => UpdateState::Error(e),
                };
                cx.notify();
            });
        })
        .detach();
    }

    pub fn download_update(&mut self, info: ReleaseInfo, window: &mut Window, cx: &mut Context<Self>) {
        self.update_state = UpdateState::Downloading(info.version.clone());
        cx.notify();

        let bg = cx.background_executor().clone();
        let url = info.dmg_url;
        cx.spawn_in(window, async move |this, cx| {
            let res = bg.spawn(async move { updater::download_dmg(&url) }).await;
            let _ = this.update_in(cx, |view, _, cx| {
                view.update_state = match res {
                    Ok(dmg_path) => UpdateState::ReadyToRestart(dmg_path),
                    Err(e) => UpdateState::Error(e),
                };
                cx.notify();
            });
        })
        .detach();
    }

    pub fn restart_to_update(&mut self, dmg_path: PathBuf, cx: &mut Context<Self>) {
        match updater::apply_dmg_and_restart(&dmg_path) {
            Ok(()) => {
                if updater::current_app_bundle().is_some() {
                    cx.quit();
                } else {
                    self.status_message = Some("Opened Envy-update.dmg".into());
                    self.update_state = UpdateState::Idle;
                    cx.notify();
                }
            }
            Err(e) => {
                self.update_state = UpdateState::Error(e);
                cx.notify();
            }
        }
    }
}

impl Render for WorkspaceView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root_label = self
            .settings
            .scan_roots
            .first()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "~".into());
        let proj_count = self.projects.len();

        let update_btn = match &self.update_state {
            UpdateState::Idle => div()
                .id("btn-update")
                .w(px(28.0))
                .h(px(28.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.0))
                .border_1()
                .border_color(EnvyColors::border_subtle())
                .text_xs()
                .text_color(EnvyColors::text_secondary())
                .cursor_pointer()
                .hover(|s| s.bg(EnvyColors::bg_hover()).text_color(EnvyColors::text_primary()))
                .tooltip(|window, cx| Tooltip::new("Check for Updates").build(window, cx))
                .on_click(cx.listener(|this, _, window, cx| this.check_for_updates(window, cx)))
                .child(IconName::Download)
                .into_any_element(),
            UpdateState::Checking => div()
                .id("btn-update")
                .w(px(28.0))
                .h(px(28.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.0))
                .border_1()
                .border_color(EnvyColors::border_subtle())
                .tooltip(|window, cx| Tooltip::new("Checking for Updates...").build(window, cx))
                .child(Spinner::new().xsmall().color(EnvyColors::text_primary()))
                .into_any_element(),
            UpdateState::UpToDate => div()
                .id("btn-update")
                .w(px(28.0))
                .h(px(28.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.0))
                .border_1()
                .border_color(EnvyColors::border_subtle())
                .text_xs()
                .text_color(EnvyColors::diff_add())
                .cursor_pointer()
                .hover(|s| s.bg(EnvyColors::bg_hover()))
                .tooltip(|window, cx| Tooltip::new("Up to date · Check again").build(window, cx))
                .on_click(cx.listener(|this, _, window, cx| this.check_for_updates(window, cx)))
                .child(IconName::Check)
                .into_any_element(),
            UpdateState::Available(info) => {
                let info_cl = info.clone();
                h_flex()
                    .id("btn-update")
                    .px(px(10.0))
                    .h(px(28.0))
                    .gap(px(6.0))
                    .items_center()
                    .rounded(px(6.0))
                    .bg(EnvyColors::accent_white())
                    .text_xs()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(EnvyColors::accent_ink())
                    .cursor_pointer()
                    .tooltip(|window, cx| Tooltip::new("Download Update").build(window, cx))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.download_update(info_cl.clone(), window, cx);
                    }))
                    .child(IconName::Download)
                    .child(format!("Update {}", info.version))
                    .into_any_element()
            }
            UpdateState::Downloading(ver) => {
                let dl_tip = format!("Downloading {ver}...");
                div()
                    .id("btn-update")
                    .w(px(28.0))
                    .h(px(28.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(EnvyColors::border_strong())
                    .bg(EnvyColors::bg_elevated())
                    .tooltip(move |window, cx| Tooltip::new(dl_tip.clone()).build(window, cx))
                    .child(Spinner::new().xsmall().color(EnvyColors::text_primary()))
                    .into_any_element()
            }
            UpdateState::ReadyToRestart(dmg) => {
                let dmg_cl = dmg.clone();
                h_flex()
                    .id("btn-update")
                    .px(px(10.0))
                    .h(px(28.0))
                    .gap(px(6.0))
                    .items_center()
                    .rounded(px(6.0))
                    .bg(EnvyColors::accent_white())
                    .text_xs()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(EnvyColors::accent_ink())
                    .cursor_pointer()
                    .tooltip(|window, cx| Tooltip::new("Install & Restart App").build(window, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.restart_to_update(dmg_cl.clone(), cx);
                    }))
                    .child(IconName::RotateCcw)
                    .child("Restart to Update")
                    .into_any_element()
            }
            UpdateState::Error(msg) => {
                let err_hint = msg.clone();
                div()
                    .id("btn-update")
                    .w(px(28.0))
                    .h(px(28.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.0))
                    .bg(EnvyColors::danger_bg())
                    .border_1()
                    .border_color(EnvyColors::danger_border())
                    .text_xs()
                    .text_color(EnvyColors::danger())
                    .cursor_pointer()
                    .tooltip(|window, cx| Tooltip::new("Update Failed · Retry").build(window, cx))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.status_message = Some(err_hint.clone());
                        this.check_for_updates(window, cx);
                    }))
                    .child(IconName::CircleAlert)
                    .into_any_element()
            }
        };

        let topbar = h_flex()
            .h(px(44.0))
            .w_full()
            .px(px(16.0))
            .justify_between()
            .items_center()
            .bg(EnvyColors::bg_surface())
            .border_b_1()
            .border_color(EnvyColors::border_subtle())
            .child(
                h_flex()
                    .gap(px(12.0))
                    .items_center()
                    .child(div().text_sm().font_weight(gpui_kit::FontWeight::SEMIBOLD).text_color(EnvyColors::text_primary()).child("envy"))
                    .child(
                        div()
                            .text_xs()
                            .text_color(EnvyColors::text_muted())
                            .child(format!("{root_label} · {proj_count} projects")),
                    ),
            )
            .child(
                h_flex()
                    .gap(px(6.0))
                    .items_center()
                    .child(update_btn)
                    .child(
                        div()
                            .id("btn-refresh")
                            .w(px(28.0))
                            .h(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(EnvyColors::border_subtle())
                            .text_xs()
                            .text_color(EnvyColors::text_secondary())
                            .cursor_pointer()
                            .hover(|s| s.bg(EnvyColors::bg_hover()).text_color(EnvyColors::text_primary()))
                            .tooltip(|window, cx| Tooltip::new("Refresh & Sync References").build(window, cx))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.refresh_workspace(window, cx);
                            }))
                            .child(if self.is_scanning {
                                Spinner::new().xsmall().color(EnvyColors::text_primary()).into_any_element()
                            } else {
                                IconName::RefreshCw.into_any_element()
                            }),
                    )
                    .child(
                        div()
                            .id("btn-history")
                            .w(px(28.0))
                            .h(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(if self.show_history {
                                EnvyColors::border_strong()
                            } else {
                                EnvyColors::border_subtle()
                            })
                            .bg(if self.show_history {
                                EnvyColors::bg_elevated()
                            } else {
                                EnvyColors::bg_surface()
                            })
                            .text_xs()
                            .text_color(if self.show_history {
                                EnvyColors::text_primary()
                            } else {
                                EnvyColors::text_secondary()
                            })
                            .cursor_pointer()
                            .hover(|s| s.bg(EnvyColors::bg_hover()))
                            .tooltip(|window, cx| Tooltip::new("Version History").build(window, cx))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_history = !this.show_history;
                                cx.notify();
                            }))
                            .child(IconName::Clock),
                    )
                    .child(
                        div()
                            .id("btn-settings")
                            .w(px(28.0))
                            .h(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(EnvyColors::border_subtle())
                            .text_xs()
                            .text_color(EnvyColors::text_secondary())
                            .cursor_pointer()
                            .hover(|s| s.bg(EnvyColors::bg_hover()).text_color(EnvyColors::text_primary()))
                            .tooltip(|window, cx| Tooltip::new("Settings").build(window, cx))
                            .on_click(cx.listener(|this, _, window, cx| {
                                let ignore = this.ignore_text.clone();
                                let include = this.include_text.clone();
                                this.settings_include_input.update(cx, |inp, cx| {
                                    inp.set_value(include, window, cx);
                                });
                                this.settings_ignore_input.update(cx, |inp, cx| {
                                    inp.set_value(ignore, window, cx);
                                });
                                this.modal = ActiveModal::Settings {
                                    roots_text: this
                                        .settings
                                        .scan_roots
                                        .iter()
                                        .map(|p| p.display().to_string())
                                        .collect(),
                                    scan_on_launch: this.settings.scan_on_launch,
                                };
                                cx.notify();
                            }))
                            .child(IconName::Settings),
                    ),
            );

        v_flex()
            .key_context("EnvyWorkspace")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|this, _: &SaveFile, window, cx| {
                this.save_active_file(window, cx);
            }))
            .on_action(cx.listener(|this, _: &UndoEdit, window, cx| {
                this.undo_active(window, cx);
            }))
            .on_action(cx.listener(|this, _: &RedoEdit, window, cx| {
                this.redo_active(window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusFilter, window, cx| {
                this.filter_input.update(cx, |inp, cx| inp.focus(window, cx));
            }))
            .size_full()
            .bg(EnvyColors::bg_app())
            .text_color(cx.theme().foreground)
            .child(topbar)
            .child(
                h_flex()
                    .flex_1()
                    .w_full()
                    .overflow_hidden()
                    .child(sidebar::render_sidebar(self, cx))
                    .child(editor::render_editor(self, cx))
                    .when(self.show_history, |el| el.child(history_drawer::render_history_drawer(self, cx))),
            )
            .child(modals::render_modals(self, cx))
            .when(self.is_scanning && !self.projects.is_empty(), |el| {
                el.child(
                    h_flex()
                        .absolute()
                        .bottom(px(16.0))
                        .right(px(16.0))
                        .px(px(12.0))
                        .py(px(8.0))
                        .gap(px(8.0))
                        .items_center()
                        .rounded(px(8.0))
                        .bg(EnvyColors::bg_elevated())
                        .border_1()
                        .border_color(EnvyColors::border_strong())
                        .text_xs()
                        .text_color(EnvyColors::text_primary())
                        .child(Spinner::new().xsmall().color(EnvyColors::text_primary()))
                        .child("Scanning..."),
                )
            })
    }
}
