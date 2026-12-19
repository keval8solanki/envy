use super::theme::{EnvyColors, EnvyLayout, fluid_spring, icon_sm};
use super::{ActiveModal, DeleteTarget, ShortcutAction, WorkspaceView};
use crate::env_file::EnvLine;
use crate::settings::{self, AppSettings, ShortcutSettings};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::component::ActiveTheme;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnimationExt, Context, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SpringAnimation, StatefulInteractiveElement, Styled, div, px, rgb, rgba,
};
use std::collections::HashSet;
use std::path::PathBuf;

pub fn render_modals(view: &WorkspaceView, cx: &mut Context<WorkspaceView>) -> impl IntoElement {
    let content = match &view.modal {
        ActiveModal::None | ActiveModal::Settings { .. } => return div().into_any_element(),
        ActiveModal::Transfer {
            line_ids,
            is_move,
            target_path,
        } => render_transfer_modal(view, line_ids.clone(), *is_move, target_path.clone(), cx).into_any_element(),
        ActiveModal::CreateFile {
            project_root,
            project_name,
        } => render_file_modal(
            view,
            format!("New .env file in {project_name}"),
            "Create File",
            Some(project_root.clone()),
            None,
            cx,
        )
        .into_any_element(),
        ActiveModal::RenameFile { old_path, old_name } => render_file_modal(
            view,
            format!("Rename {old_name}"),
            "Rename",
            None,
            Some(old_path.clone()),
            cx,
        )
        .into_any_element(),
        ActiveModal::DeleteConfirm(target) => render_delete_modal(target.clone(), cx).into_any_element(),
    };

    div()
        .id("modal-backdrop")
        .absolute()
        .inset_0()
        .bg(rgba(0x00000099))
        .flex()
        .items_center()
        .justify_center()
        .child(content)
        .into_any_element()
}

fn save_settings_from_modal(
    this: &mut WorkspaceView,
    rescan: bool,
    window: &mut gpui_kit::Window,
    cx: &mut Context<WorkspaceView>,
) {
    let new_include = this.settings_include_input.read(cx).value().to_string();
    let new_ignore = this.settings_ignore_input.read(cx).value().to_string();
    let old_shortcuts = this.settings.shortcuts.clone();

    if let ActiveModal::Settings {
        roots_text,
        scan_on_launch,
        shortcuts,
        ..
    } = &this.modal
    {
        let new_shortcuts = shortcuts.clone();
        let new_settings = AppSettings {
            scan_roots: roots_text
                .iter()
                .map(|s| settings::expand_tilde(s))
                .collect(),
            scan_on_launch: *scan_on_launch,
            shortcuts: new_shortcuts.clone(),
        };
        let _ = this.settings_store.save_settings(&new_settings);
        let _ = this.settings_store.save_include_text(&new_include);
        let _ = this.settings_store.save_ignore_text(&new_ignore);
        this.settings = new_settings;
        this.include_text = new_include;
        this.ignore_text = new_ignore;
        super::apply_keybindings(Some(&old_shortcuts), &new_shortcuts, cx);
    }

    this.modal = ActiveModal::None;
    if rescan {
        this.refresh_workspace(window, cx);
    } else {
        this.show_toast("Settings saved".to_string(), cx);
        cx.notify();
    }
}

pub fn render_settings_page(
    view: &WorkspaceView,
    cx: &mut Context<WorkspaceView>,
) -> impl IntoElement {
    let settings_open = matches!(view.modal, ActiveModal::Settings { .. });
    let (roots_text, scan_on_launch, shortcuts, recording_shortcut) = match &view.modal {
        ActiveModal::Settings {
            roots_text,
            scan_on_launch,
            shortcuts,
            recording_shortcut,
        } => (
            roots_text.clone(),
            *scan_on_launch,
            shortcuts.clone(),
            *recording_shortcut,
        ),
        _ => (
            view.settings
                .scan_roots
                .iter()
                .map(|p| p.display().to_string())
                .collect(),
            view.settings.scan_on_launch,
            view.settings.shortcuts.clone(),
            None,
        ),
    };

    let mono_font = cx.theme().mono_font_family.clone();
    let search_q = view
        .settings_search_input
        .read(cx)
        .value()
        .trim()
        .to_lowercase();
    let is_searching = !search_q.is_empty();
    let active_cat = view.settings_category.min(2);

    let categories = ["Scanning & Roots", "Workspace", "Keyboard Shortcuts"];
    let active_title = if is_searching {
        "Search Results"
    } else {
        categories.get(active_cat).copied().unwrap_or("Scanning & Roots")
    };

    let nav_items = categories.iter().enumerate().map(|(idx, label)| {
        let is_active = !is_searching && active_cat == idx;
        h_flex()
            .id(("settings-nav", idx))
            .w_full()
            .h(px(EnvyLayout::BTN_MD_H))
            .px(px(12.0))
            .items_center()
            .rounded(px(EnvyLayout::BTN_MD_RADIUS))
            .cursor_pointer()
            .border_1()
            .border_color(if is_active {
                rgb(0x2E2E35).into()
            } else {
                gpui_kit::transparent_black()
            })
            .bg(if is_active {
                EnvyColors::bg_elevated()
            } else {
                gpui_kit::transparent_black()
            })
            .hover(|s| {
                s.bg(if is_active {
                    EnvyColors::bg_elevated()
                } else {
                    EnvyColors::bg_control()
                })
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings_category = idx;
                cx.notify();
            }))
            .child(
                div()
                    .text_xs()
                    .font_weight(if is_active {
                        gpui_kit::FontWeight::MEDIUM
                    } else {
                        gpui_kit::FontWeight::NORMAL
                    })
                    .text_color(if is_active {
                        EnvyColors::text_primary()
                    } else {
                        EnvyColors::text_secondary()
                    })
                    .child(*label),
            )
    });

    let sidebar = v_flex()
        .w(px(260.0))
        .h_full()
        .flex_shrink_0()
        .bg(EnvyColors::bg_surface())
        .border_1()
        .border_color(EnvyColors::border_pane())
        .rounded(px(EnvyLayout::PANE_RADIUS))
        .p(px(12.0))
        .justify_between()
        .child(
            v_flex()
                .w_full()
                .gap(px(10.0))
                .child(
                    Input::new(&view.settings_search_input)
                        .w_full()
                        .h(px(EnvyLayout::BTN_MD_H))
                        .px(px(10.0))
                        .py(px(0.0))
                        .rounded(px(EnvyLayout::BTN_MD_RADIUS))
                        .bg(EnvyColors::bg_editor())
                        .border_1()
                        .border_color(EnvyColors::border_subtle())
                        .text_xs()
                        .prefix(
                            div()
                                .text_color(EnvyColors::text_muted())
                                .child(icon_sm(IconName::Search)),
                        ),
                )
                .child(v_flex().w_full().gap(px(3.0)).children(nav_items)),
        )
        .child(
            h_flex()
                .id("settings-back-hint")
                .w_full()
                .pt(px(10.0))
                .px(px(4.0))
                .gap(px(8.0))
                .items_center()
                .border_t_1()
                .border_color(EnvyColors::border_pane())
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.modal = ActiveModal::None;
                    cx.notify();
                }))
                .child(
                    div()
                        .h(px(20.0))
                        .px(px(6.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(5.0))
                        .bg(EnvyColors::bg_control())
                        .border_1()
                        .border_color(EnvyColors::border_subtle())
                        .text_xs()
                        .font_family(mono_font.clone())
                        .text_color(EnvyColors::text_secondary())
                        .child("Esc"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(EnvyColors::text_muted())
                        .child("Back to Workspace"),
                ),
        );

    let pane_header = h_flex()
        .w_full()
        .h(px(54.0))
        .px(px(24.0))
        .flex_shrink_0()
        .justify_between()
        .items_center()
        .border_b_1()
        .border_color(EnvyColors::border_pane())
        .child(
            h_flex()
                .gap(px(10.0))
                .items_center()
                .child(
                    div()
                        .h(px(22.0))
                        .px(px(8.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.0))
                        .bg(EnvyColors::bg_control())
                        .border_1()
                        .border_color(EnvyColors::border_subtle())
                        .text_xs()
                        .font_family(mono_font.clone())
                        .text_color(EnvyColors::text_secondary())
                        .child("Settings"),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(mono_font.clone())
                        .text_color(rgb(0x52525B))
                        .child("/"),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(EnvyColors::text_primary())
                        .child(active_title),
                ),
        )
        .child(
            h_flex()
                .gap(px(8.0))
                .items_center()
                .child(
                    div()
                        .id("settings-cancel")
                        .h(px(EnvyLayout::BTN_MD_H))
                        .px(px(12.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(EnvyLayout::BTN_MD_RADIUS))
                        .bg(EnvyColors::bg_control())
                        .border_1()
                        .border_color(EnvyColors::border_subtle())
                        .text_xs()
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(EnvyColors::text_secondary())
                        .cursor_pointer()
                        .hover(|s| {
                            s.bg(EnvyColors::bg_hover())
                                .text_color(EnvyColors::text_primary())
                        })
                        .active(|s| s.opacity(0.8))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.modal = ActiveModal::None;
                            cx.notify();
                        }))
                        .child("Cancel"),
                )
                .child(
                    div()
                        .id("settings-save-only")
                        .h(px(EnvyLayout::BTN_MD_H))
                        .px(px(12.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(EnvyLayout::BTN_MD_RADIUS))
                        .bg(EnvyColors::bg_elevated())
                        .border_1()
                        .border_color(rgb(0x2E2E35))
                        .text_xs()
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(EnvyColors::text_primary())
                        .cursor_pointer()
                        .hover(|s| s.bg(EnvyColors::bg_hover()))
                        .active(|s| s.opacity(0.8))
                        .on_click(cx.listener(|this, _, window, cx| {
                            save_settings_from_modal(this, false, window, cx);
                        }))
                        .child("Save"),
                )
                .child(
                    div()
                        .id("settings-save")
                        .h(px(EnvyLayout::BTN_MD_H))
                        .px(px(14.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(EnvyLayout::BTN_MD_RADIUS))
                        .bg(EnvyColors::accent_white())
                        .text_xs()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(EnvyColors::accent_ink())
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.9))
                        .active(|s| s.opacity(0.8))
                        .on_click(cx.listener(|this, _, window, cx| {
                            save_settings_from_modal(this, true, window, cx);
                        }))
                        .child("Save & Rescan"),
                ),
        );

    let mut root_rows = Vec::new();
    for (idx, r) in roots_text.iter().enumerate() {
        let is_default = r == "~";
        let can_remove = roots_text.len() > 1;
        root_rows.push(
            h_flex()
                .w_full()
                .h(px(34.0))
                .px(px(12.0))
                .justify_between()
                .items_center()
                .rounded(px(EnvyLayout::BTN_MD_RADIUS))
                .bg(EnvyColors::bg_surface())
                .border_1()
                .border_color(EnvyColors::border_pane())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_xs()
                        .font_family(mono_font.clone())
                        .text_color(EnvyColors::text_primary())
                        .child(r.clone()),
                )
                .child(
                    h_flex()
                        .gap(px(10.0))
                        .items_center()
                        .flex_shrink_0()
                        .child(
                            div()
                                .text_xs()
                                .text_color(EnvyColors::text_muted())
                                .child(if is_default { "Default" } else { "Custom" }),
                        )
                        .when(can_remove, |el| {
                            el.child(
                                div()
                                    .id(("rm-root", idx))
                                    .w(px(20.0))
                                    .h(px(20.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .text_color(EnvyColors::text_muted())
                                    .hover(|s| {
                                        s.bg(EnvyColors::bg_hover())
                                            .text_color(EnvyColors::text_primary())
                                    })
                                    .tooltip(|window, cx| Tooltip::new("Remove root").build(window, cx))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let ActiveModal::Settings { roots_text, .. } =
                                            &mut this.modal
                                        {
                                            if roots_text.len() > 1 {
                                                roots_text.remove(idx);
                                            }
                                        }
                                        cx.notify();
                                    }))
                                    .child(icon_sm(IconName::X)),
                            )
                        }),
                ),
        );
    }

    let show_launch = if is_searching {
        "scan automatically on launch directory index".contains(&search_q)
            || search_q.contains("launch")
            || search_q.contains("scan")
            || search_q.contains("auto")
    } else {
        active_cat == 0
    };

    let show_roots = if is_searching {
        "scan roots directories discover .env".contains(&search_q)
            || search_q.contains("root")
            || search_q.contains("dir")
            || search_q.contains("scan")
    } else {
        active_cat == 0
    };

    let show_patterns = if is_searching {
        "include exclude patterns gitignore glob".contains(&search_q)
            || search_q.contains("inc")
            || search_q.contains("exc")
            || search_q.contains("ign")
            || search_q.contains("pat")
    } else {
        active_cat == 0
    };

    let show_workspace = if is_searching {
        "workspace config storage files projects".contains(&search_q)
            || search_q.contains("work")
            || search_q.contains("conf")
    } else {
        active_cat == 1
    };

    let show_shortcuts = if is_searching {
        "keyboard shortcuts search save undo redo".contains(&search_q)
            || search_q.contains("key")
            || search_q.contains("short")
    } else {
        active_cat == 2
    };

    let launch_row = h_flex()
        .w_full()
        .pb(px(16.0))
        .border_b_1()
        .border_color(rgb(0x1E1E24))
        .justify_between()
        .items_center()
        .gap(px(16.0))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(4.0))
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(EnvyColors::text_primary())
                        .child("Scan Automatically on Launch"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(EnvyColors::text_muted())
                        .child("Re-index configured root directories whenever Envy opens."),
                ),
        )
        .child(
            div()
                .id("toggle-launch-scan")
                .w(px(36.0))
                .h(px(20.0))
                .p(px(2.0))
                .flex_shrink_0()
                .rounded_full()
                .cursor_pointer()
                .flex()
                .items_center()
                .when(scan_on_launch, |el| el.justify_end())
                .when(!scan_on_launch, |el| el.justify_start())
                .bg(if scan_on_launch {
                    EnvyColors::accent_white()
                } else {
                    EnvyColors::border_subtle()
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    if let ActiveModal::Settings { scan_on_launch, .. } = &mut this.modal {
                        *scan_on_launch = !*scan_on_launch;
                    }
                    cx.notify();
                }))
                .child(
                    div()
                        .w(px(16.0))
                        .h(px(16.0))
                        .rounded_full()
                        .bg(if scan_on_launch {
                            EnvyColors::accent_ink()
                        } else {
                            EnvyColors::text_secondary()
                        }),
                ),
        );

    let roots_section = v_flex()
        .w_full()
        .pb(px(18.0))
        .border_b_1()
        .border_color(rgb(0x1E1E24))
        .gap(px(10.0))
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .gap(px(16.0))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(3.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(EnvyColors::text_primary())
                                .child("Scan Roots"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(EnvyColors::text_muted())
                                .child("Directories Envy walks to discover .env files."),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .items_center()
                        .child(
                            div().w(px(220.0)).child(
                                Input::new(&view.settings_root_input)
                                    .w_full()
                                    .h(px(EnvyLayout::BTN_MD_H))
                                    .px(px(10.0))
                                    .py(px(0.0))
                                    .rounded(px(EnvyLayout::BTN_MD_RADIUS))
                                    .bg(EnvyColors::bg_surface())
                                    .border_1()
                                    .border_color(EnvyColors::border_subtle())
                                    .text_xs()
                                    .font_family(mono_font.clone()),
                            ),
                        )
                        .child(
                            div()
                                .id("add-root-btn")
                                .h(px(EnvyLayout::BTN_MD_H))
                                .px(px(12.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(EnvyLayout::BTN_MD_RADIUS))
                                .bg(EnvyColors::bg_control())
                                .border_1()
                                .border_color(rgb(0x2E2E35))
                                .text_xs()
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(EnvyColors::text_primary())
                                .cursor_pointer()
                                .hover(|s| s.bg(EnvyColors::bg_hover()))
                                .active(|s| s.opacity(0.8))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    let val =
                                        this.settings_root_input.read(cx).value().trim().to_string();
                                    if !val.is_empty() {
                                        if let ActiveModal::Settings { roots_text, .. } =
                                            &mut this.modal
                                        {
                                            roots_text.push(val);
                                        }
                                        this.settings_root_input
                                            .update(cx, |inp, cx| inp.set_value("", window, cx));
                                        cx.notify();
                                    }
                                }))
                                .child("+ Add Root"),
                        ),
                ),
        )
        .child(v_flex().w_full().gap(px(6.0)).children(root_rows));

    let patterns_section = h_flex()
        .w_full()
        .flex_1()
        .min_h(px(260.0))
        .gap(px(16.0))
        .items_stretch()
        .child(
            v_flex()
                .flex_1()
                .h_full()
                .min_w_0()
                .gap(px(8.0))
                .child(
                    div()
                        .w_full()
                        .text_sm()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(EnvyColors::text_primary())
                        .child("Include Patterns"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(EnvyColors::text_muted())
                        .child("Files matching these globs are indexed."),
                )
                .child(
                    div()
                        .w_full()
                        .flex_1()
                        .min_h(px(180.0))
                        .overflow_hidden()
                        .child(
                            Textarea::new(&view.settings_include_input)
                                .w_full()
                                .h_full()
                                .rounded(px(EnvyLayout::BTN_MD_RADIUS))
                                .bg(EnvyColors::bg_surface())
                                .border_1()
                                .border_color(EnvyColors::border_pane())
                                .text_xs()
                                .font_family(mono_font.clone()),
                        ),
                ),
        )
        .child(
            v_flex()
                .flex_1()
                .h_full()
                .min_w_0()
                .gap(px(8.0))
                .child(
                    div()
                        .w_full()
                        .text_sm()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(EnvyColors::text_primary())
                        .child("Exclude Patterns"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(EnvyColors::text_muted())
                        .child("Supports glob, directory (/), and negation (!) rules."),
                )
                .child(
                    div()
                        .w_full()
                        .flex_1()
                        .min_h(px(180.0))
                        .overflow_hidden()
                        .child(
                            Textarea::new(&view.settings_ignore_input)
                                .w_full()
                                .h_full()
                                .rounded(px(EnvyLayout::BTN_MD_RADIUS))
                                .bg(EnvyColors::bg_surface())
                                .border_1()
                                .border_color(EnvyColors::border_pane())
                                .text_xs()
                                .font_family(mono_font.clone()),
                        ),
                ),
        );

    let config_dir = crate::settings::SettingsStore::default_dir()
        .display()
        .to_string();
    let workspace_section = v_flex()
        .w_full()
        .gap(px(14.0))
        .child(
            h_flex()
                .w_full()
                .pb(px(14.0))
                .border_b_1()
                .border_color(rgb(0x1E1E24))
                .justify_between()
                .items_center()
                .child(
                    v_flex()
                        .gap(px(3.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(EnvyColors::text_primary())
                                .child("Settings Storage"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(EnvyColors::text_muted())
                                .child("Location where Envy persists settings, patterns, and file history."),
                        ),
                )
                .child(
                    div()
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(6.0))
                        .bg(EnvyColors::bg_surface())
                        .border_1()
                        .border_color(EnvyColors::border_pane())
                        .text_xs()
                        .font_family(mono_font.clone())
                        .text_color(EnvyColors::text_secondary())
                        .child(config_dir),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .pb(px(14.0))
                .border_b_1()
                .border_color(rgb(0x1E1E24))
                .justify_between()
                .items_center()
                .child(
                    v_flex()
                        .gap(px(3.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(EnvyColors::text_primary())
                                .child("Indexed Workspace"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(EnvyColors::text_muted())
                                .child("Projects and .env files currently loaded in memory."),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(mono_font.clone())
                        .text_color(EnvyColors::text_secondary())
                        .child(format!(
                            "{} projects · {} files",
                            view.projects.len(),
                            view.total_files
                        )),
                ),
        );

    let defaults = ShortcutSettings::default();
    let shortcut_rows = [
        (
            ShortcutAction::GlobalSearch,
            "Global Search",
            "Search variables, files, and projects",
            shortcuts.global_search.clone(),
            defaults.global_search.clone(),
        ),
        (
            ShortcutAction::SaveFile,
            "Save Active File",
            "Persist changes and record a version snapshot",
            shortcuts.save_file.clone(),
            defaults.save_file.clone(),
        ),
        (
            ShortcutAction::Undo,
            "Undo",
            "Revert the last change in the active .env file",
            shortcuts.undo.clone(),
            defaults.undo.clone(),
        ),
        (
            ShortcutAction::Redo,
            "Redo",
            "Reapply the last undone change",
            shortcuts.redo.clone(),
            defaults.redo.clone(),
        ),
        (
            ShortcutAction::CloseOverlay,
            "Close Overlay",
            "Dismiss Settings or Global Search",
            shortcuts.close_overlay.clone(),
            defaults.close_overlay.clone(),
        ),
    ];

    let shortcuts_section = v_flex()
        .w_full()
        .gap(px(14.0))
        .child(
            h_flex()
                .w_full()
                .pb(px(16.0))
                .border_b_1()
                .border_color(rgb(0x1E1E24))
                .justify_between()
                .items_center()
                .child(
                    v_flex()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(EnvyColors::text_primary())
                                .child("Keyboard Shortcuts"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(EnvyColors::text_muted())
                                .child("Click any shortcut pill and press a new key combination to rebind."),
                        ),
                )
                .child(
                    div()
                        .id("shortcuts-reset-all")
                        .h(px(EnvyLayout::BTN_MD_H))
                        .px(px(12.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(EnvyLayout::BTN_MD_RADIUS))
                        .bg(EnvyColors::bg_control())
                        .border_1()
                        .border_color(EnvyColors::border_subtle())
                        .text_xs()
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(EnvyColors::text_secondary())
                        .cursor_pointer()
                        .hover(|s| {
                            s.bg(EnvyColors::bg_hover())
                                .text_color(EnvyColors::text_primary())
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let ActiveModal::Settings {
                                shortcuts,
                                recording_shortcut,
                                ..
                            } = &mut this.modal
                            {
                                *shortcuts = ShortcutSettings::default();
                                *recording_shortcut = None;
                            }
                            cx.notify();
                        }))
                        .child("Reset Defaults"),
                ),
        )
        .children(shortcut_rows.into_iter().enumerate().map(
            |(idx, (action, title, desc, spec, default_spec))| {
                let is_recording = recording_shortcut == Some(action);
                let is_custom = spec != default_spec;
                let pill_label = if is_recording {
                    "Press shortcut…".to_string()
                } else {
                    settings::format_keybinding_display(&spec)
                };

                h_flex()
                    .w_full()
                    .pb(px(14.0))
                    .border_b_1()
                    .border_color(rgb(0x1E1E24))
                    .justify_between()
                    .items_center()
                    .child(
                        v_flex()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .text_color(EnvyColors::text_primary())
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(EnvyColors::text_muted())
                                    .child(desc),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .items_center()
                            .when(is_custom, |el| {
                                el.child(
                                    div()
                                        .id(("shortcut-reset", idx))
                                        .w(px(EnvyLayout::BTN_SM_H))
                                        .h(px(EnvyLayout::BTN_SM_H))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(EnvyLayout::BTN_SM_RADIUS))
                                        .bg(EnvyColors::bg_control())
                                        .border_1()
                                        .border_color(EnvyColors::border_pane())
                                        .cursor_pointer()
                                        .text_color(EnvyColors::text_muted())
                                        .hover(|s| {
                                            s.bg(EnvyColors::bg_hover())
                                                .text_color(EnvyColors::text_primary())
                                        })
                                        .tooltip(|window, cx| {
                                            Tooltip::new("Reset to default").build(window, cx)
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let ActiveModal::Settings {
                                                shortcuts,
                                                recording_shortcut,
                                                ..
                                            } = &mut this.modal
                                            {
                                                let d = ShortcutSettings::default();
                                                match action {
                                                    ShortcutAction::GlobalSearch => {
                                                        shortcuts.global_search = d.global_search
                                                    }
                                                    ShortcutAction::SaveFile => {
                                                        shortcuts.save_file = d.save_file
                                                    }
                                                    ShortcutAction::Undo => shortcuts.undo = d.undo,
                                                    ShortcutAction::Redo => shortcuts.redo = d.redo,
                                                    ShortcutAction::CloseOverlay => {
                                                        shortcuts.close_overlay = d.close_overlay
                                                    }
                                                }
                                                if *recording_shortcut == Some(action) {
                                                    *recording_shortcut = None;
                                                }
                                            }
                                            cx.notify();
                                        }))
                                        .child(icon_sm(IconName::RotateCcw)),
                                )
                            })
                            .child(
                                div()
                                    .id(("shortcut-edit", idx))
                                    .h(px(30.0))
                                    .px(px(12.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(7.0))
                                    .bg(if is_recording {
                                        EnvyColors::bg_elevated()
                                    } else {
                                        EnvyColors::bg_surface()
                                    })
                                    .border_1()
                                    .border_color(if is_recording {
                                        EnvyColors::accent_white()
                                    } else if is_custom {
                                        EnvyColors::border_strong()
                                    } else {
                                        EnvyColors::border_subtle()
                                    })
                                    .text_xs()
                                    .font_family(mono_font.clone())
                                    .text_color(if is_recording {
                                        EnvyColors::accent_white()
                                    } else {
                                        EnvyColors::text_primary()
                                    })
                                    .cursor_pointer()
                                    .hover(|s| s.bg(EnvyColors::bg_elevated()))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.focus_handle.focus(window, cx);
                                        if let ActiveModal::Settings {
                                            recording_shortcut, ..
                                        } = &mut this.modal
                                        {
                                            *recording_shortcut = if *recording_shortcut == Some(action)
                                            {
                                                None
                                            } else {
                                                Some(action)
                                            };
                                        }
                                        cx.notify();
                                    }))
                                    .child(pill_label),
                            ),
                    )
            },
        ))
        .child(
            div()
                .text_xs()
                .text_color(EnvyColors::text_muted())
                .child("Shortcuts update live when you click Save or Save & Rescan."),
        );

    let content_pane = v_flex()
        .flex_1()
        .min_w_0()
        .h_full()
        .bg(EnvyColors::bg_editor())
        .border_1()
        .border_color(EnvyColors::border_pane())
        .rounded(px(EnvyLayout::PANE_RADIUS))
        .overflow_hidden()
        .child(pane_header)
        .child(
            v_flex()
                .id("settings-page-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .p(px(28.0))
                .items_center()
                .child(
                    v_flex()
                        .w_full()
                        .max_w(px(760.0))
                        .flex_1()
                        .gap(px(18.0))
                        .when(show_launch, |el| el.child(launch_row))
                        .when(show_roots, |el| el.child(roots_section))
                        .when(show_patterns, |el| el.child(patterns_section))
                        .when(show_workspace, |el| el.child(workspace_section))
                        .when(show_shortcuts, |el| el.child(shortcuts_section))
                        .when(
                            !show_launch
                                && !show_roots
                                && !show_patterns
                                && !show_workspace
                                && !show_shortcuts,
                            |el| {
                                el.child(
                                    div()
                                        .py(px(40.0))
                                        .text_xs()
                                        .text_color(EnvyColors::text_muted())
                                        .child("No settings match your search."),
                                )
                            },
                        ),
                ),
        );

    h_flex()
        .id("settings-page-overlay")
        .absolute()
        .inset_0()
        .p(px(EnvyLayout::BENTO_PAD))
        .gap(px(EnvyLayout::BENTO_PAD))
        .bg(EnvyColors::bg_app())
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .child(sidebar)
        .child(content_pane)
        .with_spring(
            "settings-page-spring",
            SpringAnimation::new(fluid_spring()).to(if settings_open { 1.0 } else { 0.0 }),
            move |this, t| {
                let t = t.clamp(0.0, 1.0);
                if !settings_open && t <= 0.005 {
                    this.w(px(0.0)).h(px(0.0)).overflow_hidden().opacity(0.0)
                } else {
                    this.opacity(t)
                }
            },
        )
        .into_any_element()
}

fn render_transfer_modal(
    view: &WorkspaceView,
    line_ids: Vec<u64>,
    is_move: bool,
    target_path: Option<PathBuf>,
    cx: &mut Context<WorkspaceView>,
) -> impl IntoElement {
    let mut target_rows = Vec::new();
    let mut idx = 0usize;
    for proj in &view.projects {
        for f in &proj.files {
            if view.active_file.as_ref() == Some(&f.path) {
                continue;
            }
            let p = f.path.clone();
            let sel = target_path.as_ref() == Some(&p);
            target_rows.push(
                h_flex()
                    .id(("xfer-target", idx))
                    .w_full()
                    .h(px(34.0))
                    .px(px(12.0))
                    .justify_between()
                    .items_center()
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .bg(if sel { EnvyColors::bg_elevated() } else { EnvyColors::bg_app() })
                    .border_1()
                    .border_color(if sel {
                        EnvyColors::border_strong()
                    } else {
                        EnvyColors::border_subtle()
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let ActiveModal::Transfer { target_path, .. } = &mut this.modal {
                            *target_path = Some(p.clone());
                        }
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_xs()
                            .text_color(if sel {
                                EnvyColors::text_primary()
                            } else {
                                EnvyColors::text_secondary()
                            })
                            .child(format!("{} / {}", proj.name, f.filename)),
                    )
                    .when(sel, |el| el.child(div().text_xs().text_color(EnvyColors::text_primary()).child(IconName::Check))),
            );
            idx += 1;
        }
    }

    let action_lbl = if is_move {
        format!("Move {} variable(s)", line_ids.len())
    } else {
        format!("Copy {} variable(s)", line_ids.len())
    };

    v_flex()
        .w(px(420.0))
        .bg(EnvyColors::bg_surface())
        .border_1()
        .border_color(EnvyColors::border_strong())
        .rounded(px(12.0))
        .overflow_hidden()
        .child(
            h_flex()
                .w_full()
                .h(px(48.0))
                .px(px(16.0))
                .justify_between()
                .items_center()
                .border_b_1()
                .border_color(EnvyColors::border_subtle())
                .child(div().text_sm().font_weight(gpui_kit::FontWeight::SEMIBOLD).text_color(EnvyColors::text_primary()).child("Transfer Variable(s)"))
                .child(
                    div()
                        .id("close-xfer")
                        .cursor_pointer()
                        .text_color(EnvyColors::text_muted())
                        .tooltip(|window, cx| Tooltip::new("Close").build(window, cx))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.modal = ActiveModal::None;
                            cx.notify();
                        }))
                        .child(IconName::X),
                ),
        )
        .child(
            v_flex()
                .p(px(16.0))
                .gap(px(12.0))
                .child(
                    h_flex()
                        .w_full()
                        .p(px(3.0))
                        .gap(px(4.0))
                        .rounded(px(6.0))
                        .bg(EnvyColors::bg_app())
                        .border_1()
                        .border_color(EnvyColors::border_subtle())
                        .child(
                            div()
                                .id("tab-move")
                                .flex_1()
                                .h(px(26.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(4.0))
                                .cursor_pointer()
                                .bg(if is_move { EnvyColors::bg_elevated() } else { gpui_kit::transparent_black() })
                                .text_xs()
                                .text_color(if is_move { EnvyColors::text_primary() } else { EnvyColors::text_secondary() })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let ActiveModal::Transfer { is_move, .. } = &mut this.modal {
                                        *is_move = true;
                                    }
                                    cx.notify();
                                }))
                                .child("Move"),
                        )
                        .child(
                            div()
                                .id("tab-copy")
                                .flex_1()
                                .h(px(26.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(4.0))
                                .cursor_pointer()
                                .bg(if !is_move { EnvyColors::bg_elevated() } else { gpui_kit::transparent_black() })
                                .text_xs()
                                .text_color(if !is_move { EnvyColors::text_primary() } else { EnvyColors::text_secondary() })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let ActiveModal::Transfer { is_move, .. } = &mut this.modal {
                                        *is_move = false;
                                    }
                                    cx.notify();
                                }))
                                .child("Copy"),
                        ),
                )
                .child(
                    v_flex()
                        .id("xfer-scroll")
                        .max_h(px(200.0))
                        .overflow_y_scroll()
                        .gap(px(6.0))
                        .children(target_rows),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .h(px(48.0))
                .px(px(16.0))
                .justify_end()
                .items_center()
                .gap(px(8.0))
                .border_t_1()
                .border_color(EnvyColors::border_subtle())
                .child(
                    div()
                        .id("confirm-xfer")
                        .px(px(14.0))
                        .py(px(6.0))
                        .rounded(px(6.0))
                        .bg(EnvyColors::accent_white())
                        .text_xs()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(EnvyColors::accent_ink())
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let Some(dest) = target_path.clone() else { return; };
                            let Some(src) = this.active_file.clone() else { return; };
                            let id_set: HashSet<u64> = line_ids.iter().copied().collect();
                            let mut moved_pairs = Vec::new();
                            if let Some(src_buf) = this.buffers.get_mut(&src) {
                                for l in &src_buf.doc.lines {
                                    if let EnvLine::Pair { id, key, value, .. } = l {
                                        if id_set.contains(id) {
                                            moved_pairs.push((key.clone(), value.clone()));
                                        }
                                    }
                                }
                                if is_move {
                                    src_buf.doc.lines.retain(|l| !matches!(l, EnvLine::Pair { id, .. } if id_set.contains(id)));
                                    src_buf.selected_ids.clear();
                                    src_buf.dirty = true;
                                    let snap = src_buf.doc.lines.clone();
                                    src_buf.undo.push(snap);
                                }
                            }
                            if let Some(dest_buf) = this.buffers.get_mut(&dest) {
                                for (k, v) in moved_pairs {
                                    dest_buf.doc.upsert_pair(k, v);
                                }
                                dest_buf.dirty = true;
                                let snap = dest_buf.doc.lines.clone();
                                dest_buf.undo.push(snap);
                            }
                            this.sync_row_inputs(&src, window, cx);
                            this.sync_row_inputs(&dest, window, cx);
                            this.modal = ActiveModal::None;
                            cx.notify();
                        }))
                        .child(action_lbl),
                ),
        )
}

fn render_file_modal(
    view: &WorkspaceView,
    title: String,
    confirm_label: &'static str,
    create_root: Option<PathBuf>,
    rename_old: Option<PathBuf>,
    cx: &mut Context<WorkspaceView>,
) -> impl IntoElement {
    v_flex()
        .w(px(380.0))
        .bg(EnvyColors::bg_surface())
        .border_1()
        .border_color(EnvyColors::border_strong())
        .rounded(px(12.0))
        .overflow_hidden()
        .child(
            h_flex()
                .w_full()
                .h(px(46.0))
                .px(px(16.0))
                .justify_between()
                .items_center()
                .border_b_1()
                .border_color(EnvyColors::border_subtle())
                .child(div().text_sm().font_weight(gpui_kit::FontWeight::SEMIBOLD).text_color(EnvyColors::text_primary()).child(title))
                .child(
                    div()
                        .id("close-file-modal")
                        .cursor_pointer()
                        .text_color(EnvyColors::text_muted())
                        .tooltip(|window, cx| Tooltip::new("Close").build(window, cx))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.modal = ActiveModal::None;
                            cx.notify();
                        }))
                        .child(IconName::X),
                ),
        )
        .child(div().p(px(16.0)).child(Input::new(&view.modal_input)))
        .child(
            h_flex()
                .w_full()
                .h(px(48.0))
                .px(px(16.0))
                .justify_end()
                .items_center()
                .gap(px(8.0))
                .border_t_1()
                .border_color(EnvyColors::border_subtle())
                .child(
                    div()
                        .id("cancel-file-modal")
                        .px(px(12.0))
                        .py(px(6.0))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(EnvyColors::border_subtle())
                        .text_xs()
                        .text_color(EnvyColors::text_secondary())
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.modal = ActiveModal::None;
                            cx.notify();
                        }))
                        .child("Cancel"),
                )
                .child(
                    div()
                        .id("confirm-file-modal")
                        .px(px(14.0))
                        .py(px(6.0))
                        .rounded(px(6.0))
                        .bg(EnvyColors::accent_white())
                        .text_xs()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(EnvyColors::accent_ink())
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let name = this.modal_input.read(cx).value().to_string();
                            if let Some(root) = &create_root {
                                match this.create_file_instant(root, &name, window, cx) {
                                    Ok(()) => {
                                        this.modal = ActiveModal::None;
                                    }
                                    Err(e) => {
                                        this.status_message = Some(format!("Create failed: {e}"));
                                    }
                                }
                            } else if let Some(old) = &rename_old {
                                match this.rename_file_instant(old, &name, window, cx) {
                                    Ok(()) => {
                                        this.modal = ActiveModal::None;
                                    }
                                    Err(e) => {
                                        this.status_message = Some(format!("Rename failed: {e}"));
                                    }
                                }
                            }
                            cx.notify();
                        }))
                        .child(confirm_label),
                ),
        )
}

fn render_delete_modal(target: DeleteTarget, cx: &mut Context<WorkspaceView>) -> impl IntoElement {
    let (title, body, btn_lbl) = match &target {
        DeleteTarget::SingleVar { key, .. } => (
            format!("Delete {key}?"),
            format!("This will remove variable {key} from the active .env file."),
            "Delete Variable",
        ),
        DeleteTarget::BulkVars { line_ids } => (
            format!("Delete {} variable(s)?", line_ids.len()),
            format!("This will remove {} selected variable(s) from the active .env file.", line_ids.len()),
            "Delete Selected",
        ),
        DeleteTarget::EnvFile { filename, path } => (
            format!("Delete {filename}?"),
            format!("This will permanently remove {} from disk. This action cannot be undone.", path.display()),
            "Delete File",
        ),
    };

    v_flex()
        .w(px(400.0))
        .bg(EnvyColors::bg_surface())
        .border_1()
        .border_color(EnvyColors::border_strong())
        .rounded(px(12.0))
        .overflow_hidden()
        .child(
            h_flex()
                .w_full()
                .h(px(48.0))
                .px(px(16.0))
                .justify_between()
                .items_center()
                .border_b_1()
                .border_color(EnvyColors::border_subtle())
                .child(div().text_sm().font_weight(gpui_kit::FontWeight::SEMIBOLD).text_color(EnvyColors::text_primary()).child(title))
                .child(
                    div()
                        .id("close-del-modal")
                        .cursor_pointer()
                        .text_color(EnvyColors::text_muted())
                        .tooltip(|window, cx| Tooltip::new("Close").build(window, cx))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.modal = ActiveModal::None;
                            cx.notify();
                        }))
                        .child(IconName::X),
                ),
        )
        .child(
            div()
                .p(px(16.0))
                .text_xs()
                .text_color(EnvyColors::text_secondary())
                .child(body),
        )
        .child(
            h_flex()
                .w_full()
                .h(px(48.0))
                .px(px(16.0))
                .justify_end()
                .items_center()
                .gap(px(8.0))
                .border_t_1()
                .border_color(EnvyColors::border_subtle())
                .child(
                    div()
                        .id("cancel-del")
                        .px(px(12.0))
                        .py(px(6.0))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(EnvyColors::border_subtle())
                        .text_xs()
                        .text_color(EnvyColors::text_secondary())
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.modal = ActiveModal::None;
                            cx.notify();
                        }))
                        .child("Cancel"),
                )
                .child(
                    div()
                        .id("confirm-del")
                        .px(px(14.0))
                        .py(px(6.0))
                        .rounded(px(6.0))
                        .bg(EnvyColors::danger())
                        .text_xs()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(EnvyColors::text_primary())
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.execute_delete(target.clone(), window, cx);
                        }))
                        .child(btn_lbl),
                ),
        )
}
