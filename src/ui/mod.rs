pub mod editor;
pub mod global_search;
pub mod history_drawer;
pub mod modals;
pub mod sidebar;
pub mod theme;

use crate::env_file::{self, EnvDocument, EnvLine, QuoteStyle};
use crate::history::{HistoryStore, UndoStack, VersionEntry};
use crate::references::{self, ReferenceCandidate, ReferenceStore};
use crate::scanner::{self, ProjectGroup};
use crate::settings::{self, AppSettings, SettingsStore, ShortcutSettings};
use crate::updater::{self, ReleaseInfo};
use global_search::{SearchHit, SearchScope, collect_search_hits};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Animation, AnimationExt, App, AppContext, ClipboardItem, Context, Entity, FocusHandle,
    Focusable, InteractiveElement, IntoElement, KeyBinding, KeyDownEvent, MouseButton,
    MouseMoveEvent, ParentElement, Render, SpringAnimation, StatefulInteractiveElement, Styled,
    Subscription, Window, actions, div, ease_out_quint, px,
};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;
use theme::{EnvyColors, EnvyLayout, fluid_spring, icon_md, icon_sm};

actions!(envy, [SaveFile, UndoEdit, RedoEdit, FocusFilter, CloseOverlay]);

pub fn register_keybindings(cx: &mut App) {
    let store = SettingsStore::new(SettingsStore::default_dir());
    let shortcuts = store.load_settings().unwrap_or_default().shortcuts;
    apply_keybindings(None, &shortcuts, cx);
}

pub fn apply_keybindings(
    old: Option<&ShortcutSettings>,
    new: &ShortcutSettings,
    cx: &mut App,
) {
    if let Some(prev) = old {
        let mut clear = Vec::new();
        for spec in [
            prev.save_file.as_str(),
            prev.undo.as_str(),
            prev.redo.as_str(),
            prev.global_search.as_str(),
            prev.close_overlay.as_str(),
        ] {
            if !spec.is_empty() {
                let s: &'static str = Box::leak(spec.to_string().into_boxed_str());
                clear.push(KeyBinding::new(s, gpui_kit::NoAction, None));
                clear.push(KeyBinding::new(s, gpui_kit::NoAction, Some("Input")));
            }
        }
        cx.bind_keys(clear);
    }

    let mut bindings = Vec::new();
    let leak = |s: &str| -> &'static str { Box::leak(s.to_string().into_boxed_str()) };
    if !new.save_file.is_empty() {
        let s = leak(&new.save_file);
        bindings.push(KeyBinding::new(s, SaveFile, None));
        bindings.push(KeyBinding::new(s, SaveFile, Some("Input")));
    }
    if !new.undo.is_empty() {
        bindings.push(KeyBinding::new(leak(&new.undo), UndoEdit, None));
    }
    if !new.redo.is_empty() {
        bindings.push(KeyBinding::new(leak(&new.redo), RedoEdit, None));
    }
    if !new.global_search.is_empty() {
        let s = leak(&new.global_search);
        bindings.push(KeyBinding::new(s, FocusFilter, None));
        bindings.push(KeyBinding::new(s, FocusFilter, Some("Input")));
    }
    if !new.close_overlay.is_empty() {
        let s = leak(&new.close_overlay);
        bindings.push(KeyBinding::new(s, CloseOverlay, None));
        bindings.push(KeyBinding::new(s, CloseOverlay, Some("Input")));
    }
    cx.bind_keys(bindings);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    GlobalSearch,
    SaveFile,
    Undo,
    Redo,
    CloseOverlay,
}

fn keystroke_to_spec(ks: &gpui_kit::Keystroke) -> Option<String> {
    let key = ks.key.as_str();
    if matches!(
        key,
        "cmd" | "command" | "ctrl" | "control" | "alt" | "option" | "shift" | "platform" | "function"
    ) {
        return None;
    }
    let mut parts = Vec::new();
    if ks.modifiers.control {
        parts.push("ctrl");
    }
    if ks.modifiers.alt {
        parts.push("alt");
    }
    if ks.modifiers.shift {
        parts.push("shift");
    }
    if ks.modifiers.platform {
        parts.push("cmd");
    }
    parts.push(key);
    Some(parts.join("-"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResizePanel {
    Sidebar,
    History,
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
        shortcuts: ShortcutSettings,
        recording_shortcut: Option<ShortcutAction>,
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
    pub show_global_search: bool,
    pub global_search_input: Entity<InputState>,
    pub global_search_query: String,
    pub global_search_scope: SearchScope,
    pub global_search_index: usize,
    pub sidebar_width: f32,
    pub history_width: f32,
    pub resizing_panel: Option<ResizePanel>,
    pub resize_start_x: f32,
    pub resize_start_width: f32,
    pub toast_message: Option<String>,
    pub toast_seq: u64,
    pub adding_ids: HashSet<u64>,
    pub removing_ids: HashSet<u64>,
    pub modal: ActiveModal,
    pub modal_input: Entity<InputState>,
    pub settings_include_input: Entity<TextareaState>,
    pub settings_ignore_input: Entity<TextareaState>,
    pub settings_root_input: Entity<InputState>,
    pub settings_search_input: Entity<InputState>,
    pub settings_category: usize,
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

        let global_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search projects, files, or variables...")
        });
        let modal_input = cx.new(|cx| InputState::new(window, cx).placeholder(".env.local"));
        let settings_include_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(2)
                .default_value(include_text.clone())
        });
        let settings_ignore_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(10)
                .default_value(ignore_text.clone())
        });
        let settings_root_input = cx.new(|cx| InputState::new(window, cx).placeholder("~/Projects"));
        let settings_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search settings..."));

        let gs_sub = cx.subscribe(&global_search_input, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.global_search_query = input.read(cx).value().to_string();
                this.global_search_index = 0;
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
            show_global_search: false,
            global_search_input,
            global_search_query: String::new(),
            global_search_scope: SearchScope::All,
            global_search_index: 0,
            sidebar_width: 260.0,
            history_width: 320.0,
            resizing_panel: None,
            resize_start_x: 0.0,
            resize_start_width: 260.0,
            toast_message: None,
            toast_seq: 0,
            adding_ids: HashSet::new(),
            removing_ids: HashSet::new(),
            modal: ActiveModal::None,
            modal_input,
            settings_include_input,
            settings_ignore_input,
            settings_root_input,
            settings_search_input,
            settings_category: 0,
            autocomplete: None,
            copied_pairs: Vec::new(),
            _subs: vec![gs_sub],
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
        let new_id = env_file::next_id();
        if let Some(buf) = self.buffers.get_mut(&file_path) {
            buf.doc.lines.push(EnvLine::Pair {
                id: new_id,
                key: String::new(),
                value: String::new(),
                quote: QuoteStyle::None,
                exported: false,
            });
            buf.dirty = true;
            let snapshot = buf.doc.lines.clone();
            buf.undo.push(snapshot);
        }
        self.adding_ids.insert(new_id);
        self.sync_row_inputs(&file_path, window, cx);
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(350))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.adding_ids.remove(&new_id) {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn show_toast(&mut self, msg: String, cx: &mut Context<Self>) {
        self.toast_seq = self.toast_seq.wrapping_add(1);
        let seq = self.toast_seq;
        self.toast_message = Some(msg);
        cx.notify();

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(2500))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.toast_seq == seq {
                    this.toast_message = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn copy_text_with_toast(&mut self, text: String, toast: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.show_toast(toast, cx);
    }

    pub fn copy_variable_value(&mut self, line_id: u64, cx: &mut Context<Self>) {
        let Some(file_path) = self.active_file.as_ref() else {
            return;
        };
        let Some(buf) = self.buffers.get(file_path) else {
            return;
        };
        for line in &buf.doc.lines {
            if let EnvLine::Pair { id, key, value, .. } = line {
                if *id == line_id {
                    self.copy_text_with_toast(
                        value.clone(),
                        format!("{key} value copied"),
                        cx,
                    );
                    return;
                }
            }
        }
    }

    pub fn copy_variable_name(&mut self, line_id: u64, cx: &mut Context<Self>) {
        let Some(file_path) = self.active_file.as_ref() else {
            return;
        };
        let Some(buf) = self.buffers.get(file_path) else {
            return;
        };
        for line in &buf.doc.lines {
            if let EnvLine::Pair { id, key, .. } = line {
                if *id == line_id {
                    self.copy_text_with_toast(
                        key.clone(),
                        format!("{key} name copied"),
                        cx,
                    );
                    return;
                }
            }
        }
    }

    pub fn open_global_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_global_search = !self.show_global_search;
        if self.show_global_search {
            self.global_search_index = 0;
            self.global_search_input.update(cx, |inp, cx| {
                inp.focus(window, cx);
            });
        }
        cx.notify();
    }

    pub fn handle_autocomplete_key(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.show_global_search {
            return;
        }
        let Some(ac) = self.autocomplete.as_mut() else {
            return;
        };
        let count = ac.candidates.len().min(6);
        if count == 0 {
            return;
        }
        match ev.keystroke.key.as_str() {
            "down" => {
                ac.selected_idx = (ac.selected_idx + 1) % count;
                cx.stop_propagation();
                cx.notify();
            }
            "up" => {
                ac.selected_idx = if ac.selected_idx == 0 {
                    count - 1
                } else {
                    ac.selected_idx - 1
                };
                cx.stop_propagation();
                cx.notify();
            }
            "enter" => {
                if let Some(cand) = ac.candidates.get(ac.selected_idx) {
                    let vn = cand.var_name.clone();
                    cx.stop_propagation();
                    self.apply_autocomplete(&vn, window, cx);
                }
            }
            "escape" => {
                self.autocomplete = None;
                cx.stop_propagation();
                cx.notify();
            }
            _ => {}
        }
    }

    pub fn handle_global_search_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        if !self.show_global_search {
            return;
        }
        let (hits, _, _, _) = collect_search_hits(self);
        let key = ev.keystroke.key.as_str();
        match key {
            "down" => {
                if !hits.is_empty() {
                    self.global_search_index = (self.global_search_index + 1) % hits.len();
                    cx.notify();
                }
            }
            "up" => {
                if !hits.is_empty() {
                    self.global_search_index = if self.global_search_index == 0 {
                        hits.len() - 1
                    } else {
                        self.global_search_index - 1
                    };
                    cx.notify();
                }
            }
            "enter" => {
                if let Some(hit) = hits.get(self.global_search_index) {
                    match hit {
                        SearchHit::Variable { file_path, .. }
                        | SearchHit::File { file_path, .. } => {
                            self.active_file = Some(file_path.clone());
                        }
                        SearchHit::Project {
                            project_root,
                            first_file,
                            ..
                        } => {
                            self.collapsed_projects.remove(project_root);
                            if let Some(ff) = first_file {
                                self.active_file = Some(ff.clone());
                            }
                        }
                    }
                    self.show_global_search = false;
                    cx.notify();
                }
            }
            _ => {}
        }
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
                    self.removing_ids.insert(line_id);
                    cx.notify();
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(180)).await;
                        let _ = this.update_in(cx, |this, window, cx| {
                            this.removing_ids.remove(&line_id);
                            if let Some(buf) = this.buffers.get_mut(&file_path) {
                                buf.doc.lines.retain(|l| !matches!(l, EnvLine::Pair { id, .. } if *id == line_id));
                                buf.selected_ids.remove(&line_id);
                                buf.dirty = true;
                                let snap = buf.doc.lines.clone();
                                buf.undo.push(snap);
                            }
                            this.sync_row_inputs(&file_path, window, cx);
                            cx.notify();
                        });
                    })
                    .detach();
                }
            }
            DeleteTarget::BulkVars { line_ids } => {
                if let Some(file_path) = self.active_file.clone() {
                    let set: HashSet<u64> = line_ids.into_iter().collect();
                    for id in &set {
                        self.removing_ids.insert(*id);
                    }
                    cx.notify();
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(180)).await;
                        let _ = this.update_in(cx, |this, window, cx| {
                            for id in &set {
                                this.removing_ids.remove(id);
                            }
                            if let Some(buf) = this.buffers.get_mut(&file_path) {
                                buf.doc.lines.retain(|l| !matches!(l, EnvLine::Pair { id, .. } if set.contains(id)));
                                buf.selected_ids.clear();
                                buf.dirty = true;
                                let snap = buf.doc.lines.clone();
                                buf.undo.push(snap);
                            }
                            this.sync_row_inputs(&file_path, window, cx);
                            cx.notify();
                        });
                    })
                    .detach();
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
                .w(px(EnvyLayout::BTN_MD_H))
                .h(px(EnvyLayout::BTN_MD_H))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(EnvyLayout::BTN_MD_RADIUS))
                .bg(EnvyColors::bg_control())
                .border_1()
                .border_color(EnvyColors::border_subtle())
                .text_color(EnvyColors::text_secondary())
                .cursor_pointer()
                .hover(|s| s.bg(EnvyColors::bg_hover()).text_color(EnvyColors::text_primary()))
                .tooltip(|window, cx| Tooltip::new("Check for Updates").build(window, cx))
                .on_click(cx.listener(|this, _, window, cx| this.check_for_updates(window, cx)))
                .child(icon_md(IconName::Download))
                .into_any_element(),
            UpdateState::Checking => div()
                .id("btn-update")
                .w(px(EnvyLayout::BTN_MD_H))
                .h(px(EnvyLayout::BTN_MD_H))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(EnvyLayout::BTN_MD_RADIUS))
                .bg(EnvyColors::bg_control())
                .border_1()
                .border_color(EnvyColors::border_subtle())
                .tooltip(|window, cx| Tooltip::new("Checking for Updates...").build(window, cx))
                .child(Spinner::new().xsmall().color(EnvyColors::text_primary()))
                .into_any_element(),
            UpdateState::UpToDate => div()
                .id("btn-update")
                .w(px(EnvyLayout::BTN_MD_H))
                .h(px(EnvyLayout::BTN_MD_H))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(EnvyLayout::BTN_MD_RADIUS))
                .bg(EnvyColors::bg_control())
                .border_1()
                .border_color(EnvyColors::border_subtle())
                .text_color(EnvyColors::diff_add())
                .cursor_pointer()
                .hover(|s| s.bg(EnvyColors::bg_hover()))
                .tooltip(|window, cx| Tooltip::new("Up to date · Check again").build(window, cx))
                .on_click(cx.listener(|this, _, window, cx| this.check_for_updates(window, cx)))
                .child(icon_md(IconName::Check))
                .into_any_element(),
            UpdateState::Available(info) => {
                let info_cl = info.clone();
                h_flex()
                    .id("btn-update")
                    .px(px(12.0))
                    .h(px(EnvyLayout::BTN_MD_H))
                    .gap(px(6.0))
                    .items_center()
                    .rounded(px(EnvyLayout::BTN_MD_RADIUS))
                    .bg(EnvyColors::accent_white())
                    .text_xs()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(EnvyColors::accent_ink())
                    .cursor_pointer()
                    .tooltip(|window, cx| Tooltip::new("Download Update").build(window, cx))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.download_update(info_cl.clone(), window, cx);
                    }))
                    .child(icon_md(IconName::Download))
                    .child(format!("Update {}", info.version))
                    .into_any_element()
            }
            UpdateState::Downloading(ver) => {
                let dl_tip = format!("Downloading {ver}...");
                div()
                    .id("btn-update")
                    .w(px(EnvyLayout::BTN_MD_H))
                    .h(px(EnvyLayout::BTN_MD_H))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(EnvyLayout::BTN_MD_RADIUS))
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
                    .px(px(12.0))
                    .h(px(EnvyLayout::BTN_MD_H))
                    .gap(px(6.0))
                    .items_center()
                    .rounded(px(EnvyLayout::BTN_MD_RADIUS))
                    .bg(EnvyColors::accent_white())
                    .text_xs()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(EnvyColors::accent_ink())
                    .cursor_pointer()
                    .tooltip(|window, cx| Tooltip::new("Install & Restart App").build(window, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.restart_to_update(dmg_cl.clone(), cx);
                    }))
                    .child(icon_md(IconName::RotateCcw))
                    .child("Restart to Update")
                    .into_any_element()
            }
            UpdateState::Error(msg) => {
                let err_hint = msg.clone();
                div()
                    .id("btn-update")
                    .w(px(EnvyLayout::BTN_MD_H))
                    .h(px(EnvyLayout::BTN_MD_H))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(EnvyLayout::BTN_MD_RADIUS))
                    .bg(EnvyColors::danger_bg())
                    .border_1()
                    .border_color(EnvyColors::danger_border())
                    .text_color(EnvyColors::danger())
                    .cursor_pointer()
                    .tooltip(|window, cx| Tooltip::new("Update Failed · Retry").build(window, cx))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.status_message = Some(err_hint.clone());
                        this.check_for_updates(window, cx);
                    }))
                    .child(icon_md(IconName::CircleAlert))
                    .into_any_element()
            }
        };

        let search_trigger_label = if self.global_search_query.trim().is_empty() {
            "Search variables, files, projects…".to_string()
        } else {
            self.global_search_query.clone()
        };

        let topbar_context = if let Some(active_path) = self.active_file.as_ref() {
            if let Some(buf) = self.buffers.get(active_path) {
                let var_count = buf.row_inputs.len();
                let sync_label = if buf.dirty { "Unsaved" } else { "Synced" };
                let file_name = active_path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| ".env".into());
                let proj_name = self
                    .projects
                    .iter()
                    .find(|p| p.files.iter().any(|f| &f.path == active_path))
                    .map(|p| p.name.as_str())
                    .unwrap_or("project");
                format!("{proj_name} / {file_name} · {var_count} vars · {sync_label}")
            } else {
                active_path.display().to_string()
            }
        } else {
            format!("{root_label} · {proj_count} projects · {} files", self.total_files)
        };

        let topbar = h_flex()
            .h(px(EnvyLayout::TOPBAR_H))
            .w_full()
            .pl(px(92.0))
            .pr(px(16.0))
            .justify_between()
            .items_center()
            .bg(EnvyColors::bg_surface())
            .border_b_1()
            .border_color(EnvyColors::border_pane())
            .child(
                h_flex()
                    .gap(px(10.0))
                    .items_center()
                    .overflow_hidden()
                    .child(div().text_sm().font_weight(gpui_kit::FontWeight::SEMIBOLD).text_color(EnvyColors::text_primary()).child("envy"))
                    .child(
                        div()
                            .text_xs()
                            .text_color(EnvyColors::text_muted())
                            .child(topbar_context),
                    ),
            )
            .child(
                h_flex()
                    .id("global-search-trigger")
                    .w(px(420.0))
                    .h(px(EnvyLayout::BTN_MD_H))
                    .px(px(10.0))
                    .justify_between()
                    .items_center()
                    .rounded(px(EnvyLayout::BTN_MD_RADIUS))
                    .bg(EnvyColors::bg_control())
                    .border_1()
                    .border_color(if self.show_global_search {
                        EnvyColors::border_strong()
                    } else {
                        EnvyColors::border_subtle()
                    })
                    .cursor_pointer()
                    .hover(|s| s.border_color(EnvyColors::border_strong()).bg(EnvyColors::bg_elevated()))
                    .active(|s| s.opacity(0.8))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_global_search(window, cx);
                    }))
                    .child(
                        h_flex()
                            .flex_1()
                            .gap(px(8.0))
                            .items_center()
                            .overflow_hidden()
                            .child(
                                div()
                                    .text_color(EnvyColors::text_muted())
                                    .child(icon_sm(IconName::Search)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(if self.global_search_query.trim().is_empty() {
                                        EnvyColors::text_muted()
                                    } else {
                                        EnvyColors::text_primary()
                                    })
                                    .child(search_trigger_label),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap(px(6.0))
                            .items_center()
                            .when(!self.global_search_query.trim().is_empty(), |el| {
                                el.child(
                                    div()
                                        .id("global-search-clear")
                                        .w(px(20.0))
                                        .h(px(20.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(4.0))
                                        .text_color(EnvyColors::text_muted())
                                        .hover(|s| {
                                            s.bg(EnvyColors::bg_hover())
                                                .text_color(EnvyColors::text_primary())
                                        })
                                        .active(|s| s.opacity(0.75))
                                        .tooltip(|window, cx| Tooltip::new("Clear search").build(window, cx))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            cx.stop_propagation();
                                            this.global_search_query.clear();
                                            this.global_search_index = 0;
                                            this.global_search_input.update(cx, |inp, cx| {
                                                inp.set_value(String::new(), window, cx);
                                            });
                                            cx.notify();
                                        }))
                                        .child(theme::sized_icon(IconName::X, 12.0)),
                                )
                            })
                            .child(
                                div()
                                    .h(px(20.0))
                                    .px(px(6.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(5.0))
                                    .bg(EnvyColors::bg_elevated())
                                    .border_1()
                                    .border_color(EnvyColors::border_subtle())
                                    .text_xs()
                                    .text_color(EnvyColors::text_secondary())
                                    .child("⌘K"),
                            ),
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
                            .w(px(EnvyLayout::BTN_MD_H))
                            .h(px(EnvyLayout::BTN_MD_H))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(EnvyLayout::BTN_MD_RADIUS))
                            .bg(EnvyColors::bg_control())
                            .border_1()
                            .border_color(EnvyColors::border_subtle())
                            .text_color(EnvyColors::text_secondary())
                            .cursor_pointer()
                            .hover(|s| s.bg(EnvyColors::bg_hover()).text_color(EnvyColors::text_primary()))
                            .active(|s| s.opacity(0.75))
                            .tooltip(|window, cx| Tooltip::new("Refresh & Sync References").build(window, cx))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.refresh_workspace(window, cx);
                            }))
                            .child(if self.is_scanning {
                                Spinner::new().xsmall().color(EnvyColors::text_primary()).into_any_element()
                            } else {
                                icon_md(IconName::RefreshCw).into_any_element()
                            }),
                    )
                    .child(
                        div()
                            .id("btn-history")
                            .w(px(EnvyLayout::BTN_MD_H))
                            .h(px(EnvyLayout::BTN_MD_H))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(EnvyLayout::BTN_MD_RADIUS))
                            .border_1()
                            .border_color(if self.show_history {
                                EnvyColors::border_strong()
                            } else {
                                EnvyColors::border_subtle()
                            })
                            .bg(if self.show_history {
                                EnvyColors::bg_elevated()
                            } else {
                                EnvyColors::bg_control()
                            })
                            .text_color(if self.show_history {
                                EnvyColors::text_primary()
                            } else {
                                EnvyColors::text_secondary()
                            })
                            .cursor_pointer()
                            .hover(|s| s.bg(EnvyColors::bg_hover()).text_color(EnvyColors::text_primary()))
                            .active(|s| s.opacity(0.75))
                            .tooltip(|window, cx| Tooltip::new("Version History").build(window, cx))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_history = !this.show_history;
                                cx.notify();
                            }))
                            .child(icon_md(IconName::Clock)),
                    )
                    .child({
                        let settings_open = matches!(self.modal, ActiveModal::Settings { .. });
                        div()
                            .id("btn-settings")
                            .w(px(EnvyLayout::BTN_MD_H))
                            .h(px(EnvyLayout::BTN_MD_H))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(EnvyLayout::BTN_MD_RADIUS))
                            .border_1()
                            .border_color(if settings_open {
                                EnvyColors::border_strong()
                            } else {
                                EnvyColors::border_subtle()
                            })
                            .bg(if settings_open {
                                EnvyColors::bg_elevated()
                            } else {
                                EnvyColors::bg_control()
                            })
                            .text_color(if settings_open {
                                EnvyColors::text_primary()
                            } else {
                                EnvyColors::text_secondary()
                            })
                            .cursor_pointer()
                            .hover(|s| {
                                s.bg(EnvyColors::bg_hover())
                                    .text_color(EnvyColors::text_primary())
                            })
                            .active(|s| s.opacity(0.75))
                            .tooltip(|window, cx| Tooltip::new("Settings").build(window, cx))
                            .on_click(cx.listener(|this, _, window, cx| {
                                if matches!(this.modal, ActiveModal::Settings { .. }) {
                                    this.modal = ActiveModal::None;
                                } else {
                                    let ignore = this.ignore_text.clone();
                                    let include = this.include_text.clone();
                                    this.settings_include_input.update(cx, |inp, cx| {
                                        inp.set_value(include, window, cx);
                                    });
                                    this.settings_ignore_input.update(cx, |inp, cx| {
                                        inp.set_value(ignore, window, cx);
                                    });
                                    this.settings_root_input.update(cx, |inp, cx| {
                                        inp.set_value("", window, cx);
                                    });
                                    this.settings_search_input.update(cx, |inp, cx| {
                                        inp.set_value("", window, cx);
                                    });
                                    this.settings_category = 0;
                                    this.modal = ActiveModal::Settings {
                                        roots_text: this
                                            .settings
                                            .scan_roots
                                            .iter()
                                            .map(|p| p.display().to_string())
                                            .collect(),
                                        scan_on_launch: this.settings.scan_on_launch,
                                        shortcuts: this.settings.shortcuts.clone(),
                                        recording_shortcut: None,
                                    };
                                }
                                cx.notify();
                            }))
                            .child(icon_md(IconName::Settings))
                    }),
            );

        let is_resizing_sb = self.resizing_panel == Some(ResizePanel::Sidebar);
        let is_resizing_hist = self.resizing_panel == Some(ResizePanel::History);

        let sb_resize_handle = div()
            .id("sidebar-resize-handle")
            .w(px(6.0))
            .h_full()
            .cursor_col_resize()
            .flex()
            .justify_center()
            .items_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &gpui_kit::MouseDownEvent, _, cx| {
                    this.resizing_panel = Some(ResizePanel::Sidebar);
                    this.resize_start_x = f32::from(ev.position.x);
                    this.resize_start_width = this.sidebar_width;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .w(px(2.0))
                    .h(px(if is_resizing_sb { 64.0 } else { 32.0 }))
                    .rounded_full()
                    .bg(if is_resizing_sb {
                        EnvyColors::accent_white()
                    } else {
                        gpui_kit::transparent_black()
                    }),
            )
            .hover(|s| s.bg(EnvyColors::bg_hover()));

        let hist_resize_handle = div()
            .id("history-resize-handle")
            .w(px(6.0))
            .h_full()
            .cursor_col_resize()
            .flex()
            .justify_center()
            .items_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &gpui_kit::MouseDownEvent, _, cx| {
                    this.resizing_panel = Some(ResizePanel::History);
                    this.resize_start_x = f32::from(ev.position.x);
                    this.resize_start_width = this.history_width;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .w(px(2.0))
                    .h(px(if is_resizing_hist { 64.0 } else { 32.0 }))
                    .rounded_full()
                    .bg(if is_resizing_hist {
                        EnvyColors::accent_white()
                    } else {
                        gpui_kit::transparent_black()
                    }),
            )
            .hover(|s| s.bg(EnvyColors::bg_hover()));

        let hist_target_w = self.history_width;
        let show_hist = self.show_history;
        let history_panel = h_flex()
            .h_full()
            .overflow_hidden()
            .child(hist_resize_handle)
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .overflow_hidden()
                    .child(history_drawer::render_history_drawer(self, cx)),
            )
            .with_spring(
                "history-drawer-spring",
                SpringAnimation::new(fluid_spring()).to(if show_hist { 1.0 } else { 0.0 }),
                move |this, t| {
                    let t = t.clamp(0.0, 1.0);
                    this.w(px((hist_target_w + 6.0) * t)).opacity(t)
                },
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
                this.open_global_search(window, cx);
            }))
            .on_action(cx.listener(|this, _: &CloseOverlay, _, cx| {
                if this.show_global_search {
                    this.show_global_search = false;
                    cx.notify();
                } else if matches!(this.modal, ActiveModal::Settings { .. }) {
                    this.modal = ActiveModal::None;
                    cx.notify();
                }
            }))
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                if let ActiveModal::Settings {
                    recording_shortcut,
                    shortcuts,
                    ..
                } = &mut this.modal
                {
                    if let Some(action) = *recording_shortcut {
                        if let Some(spec) = keystroke_to_spec(&ev.keystroke) {
                            match action {
                                ShortcutAction::GlobalSearch => shortcuts.global_search = spec,
                                ShortcutAction::SaveFile => shortcuts.save_file = spec,
                                ShortcutAction::Undo => shortcuts.undo = spec,
                                ShortcutAction::Redo => shortcuts.redo = spec,
                                ShortcutAction::CloseOverlay => shortcuts.close_overlay = spec,
                            }
                            *recording_shortcut = None;
                            cx.stop_propagation();
                            cx.notify();
                            return;
                        }
                        cx.stop_propagation();
                        return;
                    }
                }
                this.handle_autocomplete_key(ev, window, cx);
            }))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                this.handle_global_search_key(ev, cx);
            }))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                let Some(panel) = this.resizing_panel else {
                    return;
                };
                let cur_x = f32::from(ev.position.x);
                match panel {
                    ResizePanel::Sidebar => {
                        let delta = cur_x - this.resize_start_x;
                        this.sidebar_width = (this.resize_start_width + delta).clamp(180.0, 420.0);
                    }
                    ResizePanel::History => {
                        let delta = this.resize_start_x - cur_x;
                        this.history_width = (this.resize_start_width + delta).clamp(220.0, 480.0);
                    }
                }
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.resizing_panel.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .size_full()
            .bg(EnvyColors::bg_app())
            .text_color(cx.theme().foreground)
            .child(topbar)
            .child(
                h_flex()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .p(px(EnvyLayout::BENTO_PAD))
                    .gap(px(1.0))
                    .overflow_hidden()
                    .child(sidebar::render_sidebar(self, cx))
                    .child(sb_resize_handle)
                    .child(editor::render_editor(self, cx))
                    .child(history_panel)
                    .child(modals::render_settings_page(self, cx)),
            )
            .child(global_search::render_global_search(self, cx))
            .child(modals::render_modals(self, cx))
            .when_some(self.toast_message.clone(), |el, msg| {
                el.child(
                    h_flex()
                        .absolute()
                        .bottom(px(16.0))
                        .right(px(16.0))
                        .px(px(12.0))
                        .h(px(34.0))
                        .gap(px(8.0))
                        .items_center()
                        .rounded(px(8.0))
                        .bg(EnvyColors::bg_elevated())
                        .border_1()
                        .border_color(EnvyColors::border_strong())
                        .text_xs()
                        .text_color(EnvyColors::text_primary())
                        .child(div().text_color(EnvyColors::diff_add()).child(icon_sm(IconName::Check)))
                        .child(msg)
                        .with_animation(
                            "toast-enter",
                            Animation::new(Duration::from_millis(EnvyLayout::MOTION_MODAL_MS))
                                .with_easing(ease_out_quint()),
                            |this, delta| this.opacity(delta).bottom(px(8.0 + 8.0 * delta)),
                        ),
                )
            })
            .when(self.is_scanning && !self.projects.is_empty() && self.toast_message.is_none(), |el| {
                el.child(
                    h_flex()
                        .absolute()
                        .bottom(px(16.0))
                        .right(px(16.0))
                        .px(px(12.0))
                        .h(px(34.0))
                        .gap(px(8.0))
                        .items_center()
                        .rounded(px(8.0))
                        .bg(EnvyColors::bg_elevated())
                        .border_1()
                        .border_color(EnvyColors::border_strong())
                        .text_xs()
                        .text_color(EnvyColors::text_primary())
                        .child(Spinner::new().xsmall().color(EnvyColors::text_primary()))
                        .child("Scanning...")
                        .with_animation(
                            "scan-pill-enter",
                            Animation::new(Duration::from_millis(EnvyLayout::MOTION_MODAL_MS))
                                .with_easing(ease_out_quint()),
                            |this, delta| this.opacity(delta).bottom(px(8.0 + 8.0 * delta)),
                        ),
                )
            })
    }
}
