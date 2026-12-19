use super::theme::{EnvyColors, EnvyLayout, sized_icon};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{Animation, AnimationExt, ease_out_quint};
use std::time::Duration;
use super::WorkspaceView;
use crate::env_file::EnvLine;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, px, rgba,
};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchScope {
    All,
    Variables,
    Files,
    Projects,
}

#[derive(Debug, Clone)]
pub enum SearchHit {
    Variable {
        file_path: PathBuf,
        project_name: String,
        filename: String,
        key: String,
        value: String,
        is_secret: bool,
    },
    File {
        file_path: PathBuf,
        project_name: String,
        filename: String,
        var_count: usize,
    },
    Project {
        project_root: PathBuf,
        project_name: String,
        file_count: usize,
        first_file: Option<PathBuf>,
    },
}

pub fn collect_search_hits(view: &WorkspaceView) -> (Vec<SearchHit>, usize, usize, usize) {
    let q = view.global_search_query.trim().to_lowercase();
    let mut var_hits = Vec::new();
    let mut file_hits = Vec::new();
    let mut proj_hits = Vec::new();

    for proj in &view.projects {
        if q.is_empty() || proj.name.to_lowercase().contains(&q) {
            proj_hits.push(SearchHit::Project {
                project_root: proj.root.clone(),
                project_name: proj.name.clone(),
                file_count: proj.files.len(),
                first_file: proj.files.first().map(|f| f.path.clone()),
            });
        }

        for f in &proj.files {
            let buf = view.buffers.get(&f.path);
            let var_count = buf.map(|b| b.doc.pairs().len()).unwrap_or(0);

            if q.is_empty()
                || f.filename.to_lowercase().contains(&q)
                || proj.name.to_lowercase().contains(&q)
            {
                file_hits.push(SearchHit::File {
                    file_path: f.path.clone(),
                    project_name: proj.name.clone(),
                    filename: f.filename.clone(),
                    var_count,
                });
            }

            if let Some(buf) = buf {
                for line in &buf.doc.lines {
                    if let EnvLine::Pair { key, value, .. } = line {
                        let key_match = key.to_lowercase().contains(&q);
                        let val_match = !q.is_empty() && value.to_lowercase().contains(&q);
                        if q.is_empty() || key_match || val_match {
                            let kl = key.to_lowercase();
                            let is_secret = kl.contains("key")
                                || kl.contains("secret")
                                || kl.contains("token")
                                || kl.contains("pass")
                                || kl.contains("auth");
                            var_hits.push(SearchHit::Variable {
                                file_path: f.path.clone(),
                                project_name: proj.name.clone(),
                                filename: f.filename.clone(),
                                key: key.clone(),
                                value: value.clone(),
                                is_secret,
                            });
                        }
                    }
                }
            }
        }
    }

    let vc = var_hits.len();
    let fc = file_hits.len();
    let pc = proj_hits.len();

    let mut combined = Vec::new();
    match view.global_search_scope {
        SearchScope::All => {
            combined.extend(var_hits.into_iter().take(8));
            combined.extend(file_hits.into_iter().take(5));
            combined.extend(proj_hits.into_iter().take(4));
        }
        SearchScope::Variables => combined.extend(var_hits.into_iter().take(20)),
        SearchScope::Files => combined.extend(file_hits.into_iter().take(20)),
        SearchScope::Projects => combined.extend(proj_hits.into_iter().take(20)),
    }

    (combined, vc, fc, pc)
}

fn mask_preview(val: &str, is_secret: bool) -> String {
    if val.is_empty() {
        return "(empty)".into();
    }
    if is_secret {
        let prefix: String = val.chars().take(6).collect();
        if val.chars().count() > 6 {
            format!("{prefix}••••••••")
        } else {
            "••••••••".into()
        }
    } else if val.chars().count() > 36 {
        let prefix: String = val.chars().take(36).collect();
        format!("{prefix}…")
    } else {
        val.to_string()
    }
}

pub fn render_global_search(view: &WorkspaceView, cx: &mut Context<WorkspaceView>) -> impl IntoElement {
    if !view.show_global_search {
        return div().into_any_element();
    }

    let (hits, vc, fc, pc) = collect_search_hits(view);
    let total = vc + fc + pc;
    let selected_idx = view
        .global_search_index
        .min(hits.len().saturating_sub(1));

    let scope_tabs = [
        (SearchScope::All, format!("All ({total})")),
        (SearchScope::Variables, format!("Variables ({vc})")),
        (SearchScope::Files, format!("Files ({fc})")),
        (SearchScope::Projects, format!("Projects ({pc})")),
    ];

    let tabs_row = h_flex()
        .w_full()
        .px(px(14.0))
        .py(px(8.0))
        .gap(px(6.0))
        .border_b_1()
        .border_color(EnvyColors::border_subtle())
        .children(scope_tabs.into_iter().enumerate().map(|(i, (scope, label))| {
            let active = view.global_search_scope == scope;
            div()
                .id(("gs-scope", i))
                .px(px(9.0))
                .py(px(3.0))
                .rounded(px(5.0))
                .border_1()
                .border_color(if active {
                    EnvyColors::accent_white()
                } else {
                    EnvyColors::border_subtle()
                })
                .bg(if active {
                    EnvyColors::accent_white()
                } else {
                    EnvyColors::bg_surface()
                })
                .text_xs()
                .font_weight(if active {
                    gpui_kit::FontWeight::SEMIBOLD
                } else {
                    gpui_kit::FontWeight::NORMAL
                })
                .text_color(if active {
                    EnvyColors::accent_ink()
                } else {
                    EnvyColors::text_secondary()
                })
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.global_search_scope = scope;
                    this.global_search_index = 0;
                    cx.notify();
                }))
                .child(label)
        }));

    let mut result_rows = Vec::new();
    let mut shown_var_hdr = false;
    let mut shown_file_hdr = false;
    let mut shown_proj_hdr = false;

    for (idx, hit) in hits.iter().enumerate() {
        let is_selected = idx == selected_idx;
        match hit {
            SearchHit::Variable {
                file_path,
                project_name,
                filename,
                key,
                value,
                is_secret,
                ..
            } => {
                if !shown_var_hdr {
                    shown_var_hdr = true;
                    result_rows.push(
                        div()
                            .px(px(10.0))
                            .pt(px(4.0))
                            .pb(px(2.0))
                            .text_xs()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(EnvyColors::text_muted())
                            .child("VARIABLES")
                            .into_any_element(),
                    );
                }
                let fp = file_path.clone();
                let key_copy_val = key.clone();
                let val_copy = value.clone();
                let key_copy_name = key.clone();
                let preview = mask_preview(value, *is_secret);
                let loc = format!("{project_name} / {filename}");

                result_rows.push(
                    h_flex()
                        .id(("gs-hit", idx))
                        .w_full()
                        .px(px(10.0))
                        .py(px(8.0))
                        .rounded(px(6.0))
                        .justify_between()
                        .items_center()
                        .cursor_pointer()
                        .bg(if is_selected {
                            EnvyColors::bg_hover()
                        } else {
                            gpui_kit::transparent_black()
                        })
                        .hover(|s| s.bg(EnvyColors::bg_hover()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.active_file = Some(fp.clone());
                            this.show_global_search = false;
                            cx.notify();
                        }))
                        .child(
                            v_flex()
                                .gap(px(2.0))
                                .flex_1()
                                .overflow_hidden()
                                .child(
                                    h_flex()
                                        .gap(px(8.0))
                                        .items_center()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                .text_color(EnvyColors::text_primary())
                                                .child(key.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(EnvyColors::text_muted())
                                                .child(preview),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(EnvyColors::text_secondary())
                                        .child(loc),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .items_center()
                                .child(
                                    div()
                                        .id(("gs-copy-val", idx))
                                        .px(px(7.0))
                                        .py(px(3.0))
                                        .rounded(px(4.0))
                                        .bg(EnvyColors::bg_surface())
                                        .border_1()
                                        .border_color(EnvyColors::border_subtle())
                                        .text_xs()
                                        .text_color(EnvyColors::text_primary())
                                        .hover(|s| s.border_color(EnvyColors::border_strong()))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.copy_text_with_toast(
                                                val_copy.clone(),
                                                format!("{key_copy_val} value copied"),
                                                cx,
                                            );
                                        }))
                                        .child("Copy value"),
                                )
                                .child(
                                    div()
                                        .id(("gs-copy-name", idx))
                                        .px(px(7.0))
                                        .py(px(3.0))
                                        .rounded(px(4.0))
                                        .bg(EnvyColors::bg_surface())
                                        .border_1()
                                        .border_color(EnvyColors::border_subtle())
                                        .text_xs()
                                        .text_color(EnvyColors::text_secondary())
                                        .hover(|s| {
                                            s.border_color(EnvyColors::border_strong())
                                                .text_color(EnvyColors::text_primary())
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.copy_text_with_toast(
                                                key_copy_name.clone(),
                                                format!("{key_copy_name} name copied"),
                                                cx,
                                            );
                                        }))
                                        .child("Copy name"),
                                ),
                        )
                        .into_any_element(),
                );
            }
            SearchHit::File {
                file_path,
                project_name,
                filename,
                var_count,
            } => {
                if !shown_file_hdr {
                    shown_file_hdr = true;
                    result_rows.push(
                        div()
                            .px(px(10.0))
                            .pt(px(6.0))
                            .pb(px(2.0))
                            .text_xs()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(EnvyColors::text_muted())
                            .child("FILES")
                            .into_any_element(),
                    );
                }
                let fp = file_path.clone();
                result_rows.push(
                    h_flex()
                        .id(("gs-hit", idx))
                        .w_full()
                        .px(px(10.0))
                        .py(px(7.0))
                        .rounded(px(6.0))
                        .justify_between()
                        .items_center()
                        .cursor_pointer()
                        .bg(if is_selected {
                            EnvyColors::bg_hover()
                        } else {
                            gpui_kit::transparent_black()
                        })
                        .hover(|s| s.bg(EnvyColors::bg_hover()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.active_file = Some(fp.clone());
                            this.show_global_search = false;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .text_xs()
                                .text_color(EnvyColors::text_primary())
                                .child(format!("{project_name} / {filename}")),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(EnvyColors::text_muted())
                                .child(format!("{var_count} vars")),
                        )
                        .into_any_element(),
                );
            }
            SearchHit::Project {
                project_root,
                project_name,
                file_count,
                first_file,
            } => {
                if !shown_proj_hdr {
                    shown_proj_hdr = true;
                    result_rows.push(
                        div()
                            .px(px(10.0))
                            .pt(px(6.0))
                            .pb(px(2.0))
                            .text_xs()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(EnvyColors::text_muted())
                            .child("PROJECTS")
                            .into_any_element(),
                    );
                }
                let root = project_root.clone();
                let ff = first_file.clone();
                result_rows.push(
                    h_flex()
                        .id(("gs-hit", idx))
                        .w_full()
                        .px(px(10.0))
                        .py(px(7.0))
                        .rounded(px(6.0))
                        .justify_between()
                        .items_center()
                        .cursor_pointer()
                        .bg(if is_selected {
                            EnvyColors::bg_hover()
                        } else {
                            gpui_kit::transparent_black()
                        })
                        .hover(|s| s.bg(EnvyColors::bg_hover()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.collapsed_projects.remove(&root);
                            if let Some(f) = ff.clone() {
                                this.active_file = Some(f);
                            }
                            this.show_global_search = false;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(EnvyColors::text_primary())
                                .child(project_name.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(EnvyColors::text_muted())
                                .child(format!("{file_count} files")),
                        )
                        .into_any_element(),
                );
            }
        }
    }

    if result_rows.is_empty() {
        result_rows.push(
            div()
                .w_full()
                .py(px(24.0))
                .flex()
                .justify_center()
                .text_xs()
                .text_color(EnvyColors::text_muted())
                .child("No matching variables, files, or projects")
                .into_any_element(),
        );
    }

    div()
        .id("gs-backdrop")
        .absolute()
        .inset_0()
        .bg(rgba(0x00000080))
        .flex()
        .justify_center()
        .pt(px(48.0))
        .on_click(cx.listener(|this, _, _, cx| {
            this.show_global_search = false;
            cx.notify();
        }))
        .child(
            v_flex()
                .id("gs-panel")
                .w(px(600.0))
                .max_h(px(480.0))
                .bg(EnvyColors::bg_elevated())
                .border_1()
                .border_color(EnvyColors::border_strong())
                .rounded(px(10.0))
                .overflow_hidden()
                .on_click(|_, _, cx| {
                    cx.stop_propagation();
                })
                .child(
                    h_flex()
                        .w_full()
                        .h(px(44.0))
                        .px(px(14.0))
                        .gap(px(10.0))
                        .items_center()
                        .border_b_1()
                        .border_color(EnvyColors::border_subtle())
                        .child(
                            div()
                                .text_sm()
                                .text_color(EnvyColors::text_secondary())
                                .child(IconName::Search),
                        )
                        .child(div().flex_1().child(Input::new(&view.global_search_input)))
                        .when(!view.global_search_query.trim().is_empty(), |el| {
                            el.child(
                                div()
                                    .id("gs-clear")
                                    .w(px(24.0))
                                    .h(px(24.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(5.0))
                                    .text_color(EnvyColors::text_muted())
                                    .cursor_pointer()
                                    .hover(|s| s.bg(EnvyColors::bg_hover()).text_color(EnvyColors::text_primary()))
                                    .active(|s| s.opacity(0.75))
                                    .tooltip(|window, cx| Tooltip::new("Clear search").build(window, cx))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.global_search_query.clear();
                                        this.global_search_index = 0;
                                        this.global_search_input.update(cx, |inp, cx| {
                                            inp.set_value(String::new(), window, cx);
                                            inp.focus(window, cx);
                                        });
                                        cx.notify();
                                    }))
                                    .child(sized_icon(IconName::X, 13.0)),
                            )
                        })
                        .child(
                            div()
                                .id("gs-esc")
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .bg(EnvyColors::bg_surface())
                                .border_1()
                                .border_color(EnvyColors::border_subtle())
                                .text_xs()
                                .text_color(EnvyColors::text_muted())
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.show_global_search = false;
                                    cx.notify();
                                }))
                                .child("Esc"),
                        ),
                )
                .child(tabs_row)
                .child(
                    v_flex()
                        .id("gs-results")
                        .w_full()
                        .max_h(px(340.0))
                        .overflow_y_scroll()
                        .p(px(8.0))
                        .gap(px(2.0))
                        .children(result_rows),
                )
                .child(
                    h_flex()
                        .w_full()
                        .h(px(30.0))
                        .px(px(14.0))
                        .items_center()
                        .justify_between()
                        .bg(EnvyColors::bg_surface())
                        .border_t_1()
                        .border_color(EnvyColors::border_subtle())
                        .text_xs()
                        .text_color(EnvyColors::text_muted())
                        .child("↑↓ Navigate · ↵ Open · Esc Close")
                        .child("⌘K Toggle"),
                )
                .with_animation(
                    "gs-modal-enter",
                    Animation::new(Duration::from_millis(EnvyLayout::MOTION_MODAL_MS))
                        .with_easing(ease_out_quint()),
                    |this, delta| this.opacity(delta).mt(px(8.0 * (1.0 - delta))),
                ),
        )
        .into_any_element()
}
