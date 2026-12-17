use super::theme::EnvyColors;
use super::{ActiveModal, DeleteTarget, WorkspaceView};
use crate::env_file::EnvLine;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, px,
};

pub fn render_editor(view: &WorkspaceView, cx: &mut Context<WorkspaceView>) -> impl IntoElement {
    let Some(active_path) = view.active_file.as_ref() else {
        let msg = if view.is_scanning {
            "Scanning directories for .env* files..."
        } else {
            "Select a .env file or click Refresh to scan."
        };
        return v_flex()
            .flex_1()
            .h_full()
            .bg(EnvyColors::bg_app())
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .child(
                div()
                    .text_sm()
                    .text_color(EnvyColors::text_primary())
                    .child(msg),
            )
            .when(view.is_scanning, |el| {
                el.child(
                    div()
                        .text_xs()
                        .text_color(EnvyColors::text_muted())
                        .child("This may take a few seconds on first launch."),
                )
            })
            .into_any_element();
    };

    let Some(buf) = view.buffers.get(active_path) else {
        return v_flex().flex_1().h_full().bg(EnvyColors::bg_app()).into_any_element();
    };

    let project_name = view
        .projects
        .iter()
        .find(|p| p.files.iter().any(|f| &f.path == active_path))
        .map(|p| p.name.clone())
        .unwrap_or_else(|| "project".into());
    let file_name = active_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| ".env".into());

    let pair_ids: Vec<u64> = buf.row_inputs.iter().map(|r| r.line_id).collect();
    let all_selected = !pair_ids.is_empty() && pair_ids.iter().all(|id| buf.selected_ids.contains(id));
    let selected_count = buf.selected_ids.len();
    let selected_vec: Vec<u64> = buf.selected_ids.iter().copied().collect();

    let header = h_flex()
        .w_full()
        .h(px(56.0))
        .px(px(24.0))
        .justify_between()
        .items_center()
        .border_b_1()
        .border_color(EnvyColors::border_subtle())
        .child(
            div()
                .text_sm()
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_color(EnvyColors::text_primary())
                .child(format!("{project_name} / {file_name}")),
        )
        .child(
            h_flex()
                .gap(px(8.0))
                .items_center()
                .child(
                    div()
                        .id("btn-undo")
                        .px(px(10.0))
                        .py(px(5.0))
                        .rounded(px(6.0))
                        .bg(EnvyColors::bg_surface())
                        .border_1()
                        .border_color(EnvyColors::border_subtle())
                        .text_xs()
                        .text_color(if buf.undo.can_undo() {
                            EnvyColors::text_primary()
                        } else {
                            EnvyColors::text_muted()
                        })
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, window, cx| this.undo_active(window, cx)))
                        .child("Undo ⌘Z"),
                )
                .child(
                    div()
                        .id("btn-redo")
                        .px(px(10.0))
                        .py(px(5.0))
                        .rounded(px(6.0))
                        .bg(EnvyColors::bg_surface())
                        .border_1()
                        .border_color(EnvyColors::border_subtle())
                        .text_xs()
                        .text_color(if buf.undo.can_redo() {
                            EnvyColors::text_primary()
                        } else {
                            EnvyColors::text_muted()
                        })
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, window, cx| this.redo_active(window, cx)))
                        .child("Redo ⌘R"),
                )
                .child(
                    div()
                        .id("btn-add-var")
                        .px(px(10.0))
                        .py(px(5.0))
                        .rounded(px(6.0))
                        .bg(EnvyColors::bg_surface())
                        .border_1()
                        .border_color(EnvyColors::border_subtle())
                        .text_xs()
                        .text_color(EnvyColors::text_primary())
                        .cursor_pointer()
                        .hover(|s| s.bg(EnvyColors::bg_hover()))
                        .on_click(cx.listener(|this, _, window, cx| this.add_variable(window, cx)))
                        .child("+ Variable"),
                )
                .child(
                    div()
                        .id("btn-save")
                        .px(px(12.0))
                        .py(px(5.0))
                        .rounded(px(6.0))
                        .bg(EnvyColors::accent_white())
                        .text_xs()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(EnvyColors::accent_ink())
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, window, cx| this.save_active_file(window, cx)))
                        .child("Save ⌘S"),
                ),
        );

    let all_ids_toggle = pair_ids.clone();
    let table_head = h_flex()
        .w_full()
        .h(px(34.0))
        .px(px(24.0))
        .gap(px(10.0))
        .items_center()
        .bg(EnvyColors::bg_surface())
        .border_b_1()
        .border_color(EnvyColors::border_subtle())
        .child(
            div()
                .id("hdr-checkbox")
                .w(px(16.0))
                .h(px(16.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .bg(if all_selected {
                    EnvyColors::accent_white()
                } else {
                    EnvyColors::bg_app()
                })
                .border_1()
                .border_color(if all_selected {
                    EnvyColors::accent_white()
                } else {
                    EnvyColors::border_strong()
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(fp) = this.active_file.clone() {
                        if let Some(b) = this.buffers.get_mut(&fp) {
                            if all_selected {
                                b.selected_ids.clear();
                            } else {
                                b.selected_ids = all_ids_toggle.iter().copied().collect();
                            }
                            cx.notify();
                        }
                    }
                }))
                .when(all_selected, |el| {
                    el.child(
                        div()
                            .text_xs()
                            .text_color(EnvyColors::accent_ink())
                            .child(IconName::Check),
                    )
                }),
        )
        .child(div().w(px(210.0)).text_xs().text_color(EnvyColors::text_muted()).child("KEY"))
        .child(div().flex_1().text_xs().text_color(EnvyColors::text_muted()).child("VALUE"))
        .child(div().w(px(96.0)).text_xs().text_color(EnvyColors::text_muted()).child("ACTIONS"));

    let sel_copy = selected_vec.clone();
    let sel_move = selected_vec.clone();
    let sel_del = selected_vec.clone();

    let bulk_bar = (selected_count > 0).then(|| {
        h_flex()
            .w_full()
            .h(px(38.0))
            .px(px(24.0))
            .justify_between()
            .items_center()
            .bg(EnvyColors::bg_elevated())
            .border_b_1()
            .border_color(EnvyColors::border_subtle())
            .child(
                div()
                    .text_xs()
                    .text_color(EnvyColors::text_primary())
                    .child(format!("{selected_count} variable(s) selected")),
            )
            .child(
                h_flex()
                    .gap(px(4.0))
                    .items_center()
                    .child(
                        div()
                            .id("bulk-copy")
                            .w(px(28.0))
                            .h(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .text_color(EnvyColors::text_secondary())
                            .hover(|s| s.bg(EnvyColors::bg_hover()).text_color(EnvyColors::text_primary()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.copy_pairs_to_clipboard(&sel_copy, cx);
                            }))
                            .child(IconName::Copy),
                    )
                    .child(
                        div()
                            .id("bulk-move")
                            .w(px(28.0))
                            .h(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .text_color(EnvyColors::text_secondary())
                            .hover(|s| s.bg(EnvyColors::bg_hover()).text_color(EnvyColors::text_primary()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.modal = ActiveModal::Transfer {
                                    line_ids: sel_move.clone(),
                                    is_move: true,
                                    target_path: None,
                                };
                                cx.notify();
                            }))
                            .child(IconName::ArrowLeftRight),
                    )
                    .child(
                        div()
                            .id("bulk-del")
                            .w(px(28.0))
                            .h(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .text_color(EnvyColors::danger())
                            .hover(|s| s.bg(EnvyColors::danger_bg()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.modal = ActiveModal::DeleteConfirm(DeleteTarget::BulkVars {
                                    line_ids: sel_del.clone(),
                                });
                                cx.notify();
                            }))
                            .child(IconName::Trash),
                    ),
            )
    });

    let mut rows_el = Vec::new();
    for (idx, r) in buf.row_inputs.iter().enumerate() {
        let lid = r.line_id;
        let is_sel = buf.selected_ids.contains(&lid);
        let key_str = buf
            .doc
            .lines
            .iter()
            .find_map(|l| match l {
                EnvLine::Pair { id, key, .. } if *id == lid => Some(key.clone()),
                _ => None,
            })
            .unwrap_or_default();
        let is_ref = view.ref_store.get(active_path, &key_str).is_some();

        let ac_dropdown = view.autocomplete.as_ref().and_then(|ac| {
            if ac.line_id != lid || ac.candidates.is_empty() {
                return None;
            }
            let mut opts = Vec::new();
            for (c_idx, cand) in ac.candidates.iter().take(6).enumerate() {
                let vn = cand.var_name.clone();
                let sl = cand.source_label.clone();
                let is_cur = c_idx == ac.selected_idx;
                opts.push(
                    h_flex()
                        .id(("ac-opt", c_idx))
                        .w_full()
                        .h(px(30.0))
                        .px(px(10.0))
                        .justify_between()
                        .items_center()
                        .rounded(px(5.0))
                        .cursor_pointer()
                        .bg(if is_cur {
                            EnvyColors::bg_elevated()
                        } else {
                            gpui_kit::transparent_black()
                        })
                        .hover(|s| s.bg(EnvyColors::bg_hover()))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.apply_autocomplete(&vn, window, cx);
                        }))
                        .child(
                            div()
                                .text_xs()
                                .text_color(EnvyColors::text_primary())
                                .child(format!("${}", cand.var_name)),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(EnvyColors::text_muted())
                                .child(sl),
                        ),
                );
            }
            Some(
                v_flex()
                    .w_full()
                    .mt(px(4.0))
                    .p(px(6.0))
                    .gap(px(2.0))
                    .rounded(px(8.0))
                    .bg(EnvyColors::bg_surface())
                    .border_1()
                    .border_color(EnvyColors::border_strong())
                    .children(opts),
            )
        });

        let key_del = key_str.clone();
        let row = v_flex()
            .w_full()
            .child(
                h_flex()
                    .w_full()
                    .min_h(px(38.0))
                    .gap(px(10.0))
                    .items_center()
                    .child(
                        div()
                            .id(("row-cb", idx))
                            .w(px(16.0))
                            .h(px(16.0))
                            .rounded(px(4.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .bg(if is_sel {
                                EnvyColors::accent_white()
                            } else {
                                EnvyColors::bg_surface()
                            })
                            .border_1()
                            .border_color(if is_sel {
                                EnvyColors::accent_white()
                            } else {
                                EnvyColors::border_subtle()
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(fp) = this.active_file.clone() {
                                    if let Some(b) = this.buffers.get_mut(&fp) {
                                        if b.selected_ids.contains(&lid) {
                                            b.selected_ids.remove(&lid);
                                        } else {
                                            b.selected_ids.insert(lid);
                                        }
                                        cx.notify();
                                    }
                                }
                            }))
                            .when(is_sel, |el| {
                                el.child(
                                    div()
                                        .text_xs()
                                        .text_color(EnvyColors::accent_ink())
                                        .child(IconName::Check),
                                )
                            }),
                    )
                    .child(div().w(px(210.0)).child(Input::new(&r.key_input)))
                    .child(
                        h_flex()
                            .flex_1()
                            .gap(px(6.0))
                            .items_center()
                            .child(div().flex_1().child(Input::new(&r.val_input)))
                            .when(is_ref, |el| {
                                el.child(
                                    div()
                                        .px(px(6.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .bg(EnvyColors::bg_elevated())
                                        .border_1()
                                        .border_color(EnvyColors::border_subtle())
                                        .text_xs()
                                        .text_color(EnvyColors::text_secondary())
                                        .child("ref"),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .w(px(96.0))
                            .gap(px(4.0))
                            .justify_end()
                            .items_center()
                            .child(
                                div()
                                    .id(("row-copy", idx))
                                    .w(px(28.0))
                                    .h(px(28.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(6.0))
                                    .cursor_pointer()
                                    .text_color(EnvyColors::text_muted())
                                    .hover(|s| s.bg(EnvyColors::bg_hover()).text_color(EnvyColors::text_primary()))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.copy_pairs_to_clipboard(&[lid], cx);
                                    }))
                                    .child(IconName::Copy),
                            )
                            .child(
                                div()
                                    .id(("row-move", idx))
                                    .w(px(28.0))
                                    .h(px(28.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(6.0))
                                    .cursor_pointer()
                                    .text_color(EnvyColors::text_muted())
                                    .hover(|s| s.bg(EnvyColors::bg_hover()).text_color(EnvyColors::text_primary()))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.modal = ActiveModal::Transfer {
                                            line_ids: vec![lid],
                                            is_move: true,
                                            target_path: None,
                                        };
                                        cx.notify();
                                    }))
                                    .child(IconName::ArrowLeftRight),
                            )
                            .child(
                                div()
                                    .id(("row-del", idx))
                                    .w(px(28.0))
                                    .h(px(28.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(6.0))
                                    .cursor_pointer()
                                    .text_color(EnvyColors::danger())
                                    .hover(|s| s.bg(EnvyColors::danger_bg()))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.modal = ActiveModal::DeleteConfirm(DeleteTarget::SingleVar {
                                            line_id: lid,
                                            key: key_del.clone(),
                                        });
                                        cx.notify();
                                    }))
                                    .child(IconName::Trash),
                            ),
                    ),
            )
            .when_some(ac_dropdown, |el, dd| el.child(dd));

        rows_el.push(row);
    }

    let var_count = buf.row_inputs.len();
    let dirty_label = if buf.dirty { "Unsaved changes" } else { "Saved" };
    let footer = h_flex()
        .w_full()
        .h(px(32.0))
        .px(px(24.0))
        .justify_between()
        .items_center()
        .bg(EnvyColors::bg_surface())
        .border_t_1()
        .border_color(EnvyColors::border_subtle())
        .child(
            div()
                .text_xs()
                .text_color(EnvyColors::text_primary())
                .child(format!("{} · {var_count} variables · {dirty_label}", active_path.display())),
        )
        .child(
            div()
                .text_xs()
                .text_color(EnvyColors::text_muted())
                .child("⌘S Save · ⌘Z Undo · ⌘R Redo"),
        );

    v_flex()
        .flex_1()
        .h_full()
        .bg(EnvyColors::bg_app())
        .child(header)
        .child(table_head)
        .when_some(bulk_bar, |el, bar| el.child(bar))
        .child(
            v_flex()
                .id("editor-rows-scroll")
                .flex_1()
                .w_full()
                .overflow_y_scroll()
                .px(px(24.0))
                .py(px(14.0))
                .gap(px(10.0))
                .children(rows_el),
        )
        .child(footer)
        .into_any_element()
}
