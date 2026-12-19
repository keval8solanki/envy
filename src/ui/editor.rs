use super::theme::{EnvyColors, EnvyLayout, fluid_spring, icon_md, icon_sm, sized_icon};
use super::{ActiveModal, DeleteTarget, WorkspaceView};
use crate::env_file::EnvLine;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnimationExt, Context, InteractiveElement, IntoElement, ParentElement, SpringAnimation,
    StatefulInteractiveElement, Styled, div, px,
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
            .bg(EnvyColors::bg_editor())
            .rounded(px(EnvyLayout::PANE_RADIUS))
            .border_1()
            .border_color(EnvyColors::border_pane())
            .overflow_hidden()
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
        return v_flex()
            .flex_1()
            .h_full()
            .bg(EnvyColors::bg_editor())
            .rounded(px(EnvyLayout::PANE_RADIUS))
            .border_1()
            .border_color(EnvyColors::border_pane())
            .overflow_hidden()
            .into_any_element();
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
    let mono_font = cx.theme().mono_font_family.clone();

    let header = h_flex()
        .flex_shrink_0()
        .w_full()
        .h(px(56.0))
        .px(px(24.0))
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
                        .text_sm()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(EnvyColors::text_primary())
                        .child(format!("{project_name} / {file_name}")),
                )
                .when(buf.dirty, |el| {
                    el.child(
                        h_flex()
                            .h(px(22.0))
                            .px(px(8.0))
                            .gap(px(5.0))
                            .items_center()
                            .rounded(px(6.0))
                            .bg(EnvyColors::bg_elevated())
                            .border_1()
                            .border_color(EnvyColors::border_subtle())
                            .child(div().w(px(5.0)).h(px(5.0)).rounded_full().bg(EnvyColors::accent_white()))
                            .child(div().text_xs().text_color(EnvyColors::text_secondary()).child("Unsaved")),
                    )
                }),
        )
        .child(
            h_flex()
                .gap(px(8.0))
                .items_center()
                .child(
                    h_flex()
                        .id("btn-add-var")
                        .h(px(EnvyLayout::BTN_MD_H))
                        .px(px(12.0))
                        .gap(px(6.0))
                        .items_center()
                        .rounded(px(EnvyLayout::BTN_MD_RADIUS))
                        .bg(EnvyColors::bg_control())
                        .border_1()
                        .border_color(EnvyColors::border_subtle())
                        .text_xs()
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(EnvyColors::text_primary())
                        .cursor_pointer()
                        .hover(|s| s.bg(EnvyColors::bg_hover()).border_color(EnvyColors::border_strong()))
                        .active(|s| s.opacity(0.75))
                        .on_click(cx.listener(|this, _, window, cx| this.add_variable(window, cx)))
                        .child(icon_md(IconName::Plus))
                        .child("Variable"),
                )
                .child(
                    h_flex()
                        .id("btn-save")
                        .h(px(EnvyLayout::BTN_MD_H))
                        .px(px(14.0))
                        .gap(px(6.0))
                        .items_center()
                        .rounded(px(EnvyLayout::BTN_MD_RADIUS))
                        .bg(EnvyColors::accent_white())
                        .text_xs()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(EnvyColors::accent_ink())
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.92))
                        .active(|s| s.opacity(0.8))
                        .on_click(cx.listener(|this, _, window, cx| this.save_active_file(window, cx)))
                        .child("Save")
                        .child(div().text_color(EnvyColors::text_muted()).child("⌘S")),
                ),
        );

    let all_ids_toggle = pair_ids.clone();
    let table_head = h_flex()
        .flex_shrink_0()
        .w_full()
        .h(px(36.0))
        .px(px(32.0))
        .gap(px(12.0))
        .items_center()
        .border_b_1()
        .border_color(EnvyColors::border_pane())
        .child(
            div()
                .id("hdr-checkbox")
                .w(px(16.0))
                .h(px(16.0))
                .rounded(px(5.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .bg(if all_selected {
                    EnvyColors::accent_white()
                } else {
                    EnvyColors::bg_control()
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
                            .text_color(EnvyColors::accent_ink())
                            .child(sized_icon(IconName::Check, 11.0)),
                    )
                }),
        )
        .child(div().w(px(210.0)).text_xs().text_color(EnvyColors::text_muted()).child("KEY"))
        .child(div().flex_1().text_xs().text_color(EnvyColors::text_muted()).child("VALUE"))
        .child(
            div()
                .w(px(52.0))
                .flex()
                .justify_end()
                .text_xs()
                .text_color(EnvyColors::text_muted())
                .child("ACTIONS"),
        );

    let sel_copy = selected_vec.clone();
    let sel_move = selected_vec.clone();
    let sel_del = selected_vec.clone();

    let has_sel = selected_count > 0;
    let bulk_bar = h_flex()
        .absolute()
        .bottom(px(16.0))
        .left_0()
        .right_0()
        .justify_center()
        .overflow_hidden()
        .child(
            h_flex()
                .h(px(40.0))
                .px(px(12.0))
                .gap(px(10.0))
                .items_center()
                .rounded(px(10.0))
                .bg(EnvyColors::bg_control())
                .border_1()
                .border_color(EnvyColors::border_strong())
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(EnvyColors::text_primary())
                        .child(format!("{selected_count} variables selected")),
                )
                .child(div().w(px(1.0)).h(px(16.0)).bg(EnvyColors::border_subtle()))
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .items_center()
                        .child(
                            h_flex()
                                .id("bulk-copy")
                                .h(px(EnvyLayout::BTN_SM_H))
                                .px(px(10.0))
                                .gap(px(5.0))
                                .items_center()
                                .rounded(px(EnvyLayout::BTN_SM_RADIUS))
                                .bg(EnvyColors::bg_elevated())
                                .border_1()
                                .border_color(EnvyColors::border_subtle())
                                .cursor_pointer()
                                .text_xs()
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(EnvyColors::text_primary())
                                .hover(|s| s.bg(EnvyColors::bg_hover()))
                                .active(|s| s.opacity(0.75))
                                .tooltip(|window, cx| Tooltip::new("Copy selected").build(window, cx))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.copy_pairs_to_clipboard(&sel_copy, cx);
                                }))
                                .child(icon_sm(IconName::Copy))
                                .child("Copy"),
                        )
                        .child(
                            h_flex()
                                .id("bulk-move")
                                .h(px(EnvyLayout::BTN_SM_H))
                                .px(px(10.0))
                                .gap(px(5.0))
                                .items_center()
                                .rounded(px(EnvyLayout::BTN_SM_RADIUS))
                                .bg(EnvyColors::bg_elevated())
                                .border_1()
                                .border_color(EnvyColors::border_subtle())
                                .cursor_pointer()
                                .text_xs()
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(EnvyColors::text_primary())
                                .hover(|s| s.bg(EnvyColors::bg_hover()))
                                .active(|s| s.opacity(0.75))
                                .tooltip(|window, cx| Tooltip::new("Move selected").build(window, cx))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.modal = ActiveModal::Transfer {
                                        line_ids: sel_move.clone(),
                                        is_move: true,
                                        target_path: None,
                                    };
                                    cx.notify();
                                }))
                                .child(icon_sm(IconName::ArrowLeftRight))
                                .child("Move to…"),
                        )
                        .child(
                            h_flex()
                                .id("bulk-del")
                                .h(px(EnvyLayout::BTN_SM_H))
                                .px(px(10.0))
                                .gap(px(5.0))
                                .items_center()
                                .rounded(px(EnvyLayout::BTN_SM_RADIUS))
                                .bg(EnvyColors::danger_bg())
                                .border_1()
                                .border_color(EnvyColors::danger_border())
                                .cursor_pointer()
                                .text_xs()
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(EnvyColors::danger())
                                .hover(|s| s.bg(EnvyColors::danger_border()))
                                .active(|s| s.opacity(0.75))
                                .tooltip(|window, cx| Tooltip::new("Delete selected").build(window, cx))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.modal = ActiveModal::DeleteConfirm(DeleteTarget::BulkVars {
                                        line_ids: sel_del.clone(),
                                    });
                                    cx.notify();
                                }))
                                .child(icon_sm(IconName::Trash))
                                .child("Delete"),
                        ),
                ),
        )
        .with_spring(
            "bulk-bar-spring",
            SpringAnimation::new(fluid_spring()).to(if has_sel { 1.0 } else { 0.0 }),
            move |this, t| {
                let t = t.clamp(0.0, 1.0);
                this.h(px(42.0 * t))
                    .opacity(t)
                    .bottom(px(6.0 + 10.0 * t))
            },
        );

    let mut rows_el = Vec::new();
    for (idx, r) in buf.row_inputs.iter().enumerate() {
        let lid = r.line_id;
        let is_sel = buf.selected_ids.contains(&lid);
        let is_adding = view.adding_ids.contains(&lid);
        let is_removing = view.removing_ids.contains(&lid);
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
            let visible_count = ac.candidates.len().min(6);
            let mut opts = Vec::new();
            for (c_idx, cand) in ac.candidates.iter().take(6).enumerate() {
                let vn = cand.var_name.clone();
                let sl = cand.source_label.clone();
                let is_cur = c_idx == ac.selected_idx;
                opts.push(
                    h_flex()
                        .id(("ac-opt", c_idx))
                        .w_full()
                        .h(px(EnvyLayout::BTN_MD_H))
                        .px(px(10.0))
                        .justify_between()
                        .items_center()
                        .rounded(px(EnvyLayout::BTN_MD_RADIUS))
                        .cursor_pointer()
                        .bg(if is_cur {
                            EnvyColors::bg_elevated()
                        } else {
                            gpui_kit::transparent_black()
                        })
                        .border_1()
                        .border_color(if is_cur {
                            EnvyColors::border_strong()
                        } else {
                            gpui_kit::transparent_black()
                        })
                        .hover(|s| s.bg(EnvyColors::bg_hover()))
                        .active(|s| s.opacity(0.8))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.apply_autocomplete(&vn, window, cx);
                        }))
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .items_center()
                                .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(if is_cur {
                                    EnvyColors::diff_add()
                                } else {
                                    EnvyColors::border_strong()
                                }))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(if is_cur {
                                            gpui_kit::FontWeight::SEMIBOLD
                                        } else {
                                            gpui_kit::FontWeight::NORMAL
                                        })
                                        .text_color(if is_cur {
                                            EnvyColors::text_primary()
                                        } else {
                                            EnvyColors::text_secondary()
                                        })
                                        .child(format!("${}", cand.var_name)),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap(px(6.0))
                                .items_center()
                                .child(
                                    div()
                                        .h(px(20.0))
                                        .px(px(7.0))
                                        .flex()
                                        .items_center()
                                        .rounded(px(5.0))
                                        .bg(EnvyColors::bg_surface())
                                        .border_1()
                                        .border_color(EnvyColors::border_subtle())
                                        .text_xs()
                                        .text_color(EnvyColors::text_secondary())
                                        .child(sl),
                                )
                                .when(is_cur, |el| {
                                    el.child(
                                        div()
                                            .text_xs()
                                            .text_color(EnvyColors::text_muted())
                                            .child("↵"),
                                    )
                                }),
                        ),
                );
            }
            let match_word = if visible_count == 1 { "match" } else { "matches" };
            Some(
                v_flex()
                    .w_full()
                    .mt(px(6.0))
                    .p(px(6.0))
                    .gap(px(4.0))
                    .rounded(px(EnvyLayout::PANE_RADIUS))
                    .bg(EnvyColors::bg_control())
                    .border_1()
                    .border_color(EnvyColors::border_strong())
                    .child(
                        h_flex()
                            .w_full()
                            .h(px(22.0))
                            .px(px(8.0))
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .text_color(EnvyColors::text_muted())
                                    .child("VARIABLE REFERENCES"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(EnvyColors::text_muted())
                                    .child(format!("{visible_count} {match_word}")),
                            ),
                    )
                    .children(opts)
                    .child(
                        h_flex()
                            .w_full()
                            .h(px(26.0))
                            .pt(px(6.0))
                            .px(px(8.0))
                            .items_center()
                            .border_t_1()
                            .border_color(EnvyColors::border_pane())
                            .text_xs()
                            .text_color(EnvyColors::text_muted())
                            .child("↑↓ Navigate  ·  ↵ Insert  ·  Esc Dismiss"),
                    ),
            )
        });

        let has_ac = ac_dropdown.is_some();
        let key_del = key_str.clone();
        let key_input_el = Input::new(&r.key_input)
            .w_full()
            .h(px(EnvyLayout::BTN_MD_H))
            .px(px(10.0))
            .py(px(0.0))
            .rounded(px(EnvyLayout::BTN_MD_RADIUS))
            .bg(EnvyColors::bg_input())
            .border_1()
            .border_color(EnvyColors::border_pane())
            .text_xs()
            .font_family(mono_font.clone())
            .suffix(
                div()
                    .id(("row-copy-name", idx))
                    .w(px(22.0))
                    .h(px(22.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(5.0))
                    .cursor_pointer()
                    .text_color(EnvyColors::text_muted())
                    .hover(|s| {
                        s.bg(EnvyColors::bg_hover())
                            .text_color(EnvyColors::text_primary())
                    })
                    .tooltip(|window, cx| Tooltip::new("Copy variable name").build(window, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.copy_variable_name(lid, cx);
                    }))
                    .child(sized_icon(IconName::Copy, 12.0)),
            );

        let val_copy_btn = div()
            .id(("row-copy", idx))
            .w(px(22.0))
            .h(px(22.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(5.0))
            .cursor_pointer()
            .text_color(EnvyColors::text_muted())
            .hover(|s| {
                s.bg(EnvyColors::bg_hover())
                    .text_color(EnvyColors::text_primary())
            })
            .tooltip(|window, cx| Tooltip::new("Copy variable value").build(window, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.copy_variable_value(lid, cx);
            }))
            .child(sized_icon(IconName::Copy, 12.0));

        let val_input_el = Input::new(&r.val_input)
            .w_full()
            .h(px(EnvyLayout::BTN_MD_H))
            .px(px(10.0))
            .py(px(0.0))
            .rounded(px(EnvyLayout::BTN_MD_RADIUS))
            .bg(EnvyColors::bg_input())
            .border_1()
            .border_color(EnvyColors::border_pane())
            .text_xs()
            .font_family(mono_font.clone())
            .suffix(
                h_flex()
                    .gap(px(4.0))
                    .items_center()
                    .when(is_ref, |el| {
                        el.child(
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
                                .font_family(mono_font.clone())
                                .text_color(EnvyColors::text_secondary())
                                .child("ref"),
                        )
                    })
                    .child(val_copy_btn),
            );

        let row = v_flex()
            .flex_shrink_0()
            .w_full()
            .child(
                h_flex()
                    .w_full()
                    .min_h(px(44.0))
                    .px(px(8.0))
                    .gap(px(12.0))
                    .items_center()
                    .rounded(px(10.0))
                    .bg(if is_sel {
                        EnvyColors::bg_control()
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .border_1()
                    .border_color(if is_sel {
                        EnvyColors::border_subtle()
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .hover(|s| s.bg(EnvyColors::bg_surface()))
                    .child(
                        div()
                            .id(("row-cb", idx))
                            .flex_shrink_0()
                            .w(px(16.0))
                            .h(px(16.0))
                            .rounded(px(5.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .bg(if is_sel {
                                EnvyColors::accent_white()
                            } else {
                                EnvyColors::bg_control()
                            })
                            .border_1()
                            .border_color(if is_sel {
                                EnvyColors::accent_white()
                            } else {
                                EnvyColors::border_strong()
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
                                        .text_color(EnvyColors::accent_ink())
                                        .child(sized_icon(IconName::Check, 11.0)),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .w(px(210.0))
                            .child(key_input_el),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(val_input_el),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .w(px(52.0))
                            .justify_end()
                            .items_center()
                            .child(
                                div()
                                    .id(("row-del", idx))
                                    .w(px(EnvyLayout::BTN_SM_H))
                                    .h(px(EnvyLayout::BTN_SM_H))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(EnvyLayout::BTN_SM_RADIUS))
                                    .bg(EnvyColors::danger_bg())
                                    .border_1()
                                    .border_color(EnvyColors::danger_border())
                                    .cursor_pointer()
                                    .text_color(EnvyColors::danger())
                                    .hover(|s| s.bg(EnvyColors::danger_border()))
                                    .tooltip(|window, cx| Tooltip::new("Delete variable").build(window, cx))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.modal = ActiveModal::DeleteConfirm(DeleteTarget::SingleVar {
                                            line_id: lid,
                                            key: key_del.clone(),
                                        });
                                        cx.notify();
                                    }))
                                    .child(icon_sm(IconName::Trash)),
                            ),
                    ),
            )
            .when_some(ac_dropdown, |el, dd| el.child(dd));

        let row = if is_adding || is_removing {
            row.with_spring(
                ("var-row-spring", lid),
                SpringAnimation::new(fluid_spring())
                    .to(if is_removing { 0.0 } else { 1.0 })
                    .from(if is_removing { 1.0 } else { 0.0 }),
                move |this, t| {
                    let t = t.clamp(0.0, 1.0);
                    if has_ac && t > 0.98 {
                        this.opacity(t)
                    } else {
                        this.h(px(44.0 * t)).opacity(t).overflow_hidden()
                    }
                },
            )
            .into_any_element()
        } else {
            row.into_any_element()
        };

        rows_el.push(row);
    }

    v_flex()
        .flex_1()
        .min_h_0()
        .h_full()
        .relative()
        .bg(EnvyColors::bg_editor())
        .rounded(px(EnvyLayout::PANE_RADIUS))
        .border_1()
        .border_color(EnvyColors::border_pane())
        .overflow_hidden()
        .child(header)
        .child(table_head)
        .child(
            v_flex()
                .id("editor-rows-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .px(px(24.0))
                .pt(px(12.0))
                .pb(px(if selected_count > 0 { 64.0 } else { 14.0 }))
                .gap(px(6.0))
                .children(rows_el),
        )
        .child(bulk_bar)
        .into_any_element()
}
