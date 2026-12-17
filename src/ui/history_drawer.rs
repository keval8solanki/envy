use super::theme::EnvyColors;
use super::WorkspaceView;
use crate::env_file::EnvDocument;
use crate::history::{self, DiffOp};
use gpui_kit::assets::IconName;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, px,
};

pub fn render_history_drawer(view: &WorkspaceView, cx: &mut Context<WorkspaceView>) -> impl IntoElement {
    let header = h_flex()
        .w_full()
        .justify_between()
        .items_center()
        .child(
            div()
                .text_sm()
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_color(EnvyColors::text_primary())
                .child("Version History"),
        )
        .child(
            div()
                .id("close-history")
                .p(px(4.0))
                .rounded(px(4.0))
                .cursor_pointer()
                .text_xs()
                .text_color(EnvyColors::text_muted())
                .hover(|s| s.bg(EnvyColors::bg_hover()).text_color(EnvyColors::text_primary()))
                .tooltip(|window, cx| Tooltip::new("Close History").build(window, cx))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.show_history = false;
                    cx.notify();
                }))
                .child(IconName::X),
        );

    let mut card_specs = Vec::new();
    if let Some(active_path) = view.active_file.as_ref() {
        if let Some(buf) = view.buffers.get(active_path) {
            if buf.dirty {
                let current_raw = buf.doc.serialize();
                let prev_raw = buf.history.first().map(|h| h.content.as_str()).unwrap_or("");
                let diff = history::compute_diff(prev_raw, &current_raw);
                card_specs.push((
                    0usize,
                    "Unsaved draft".into(),
                    diff.added,
                    diff.removed,
                    diff.lines,
                    true,
                    None,
                ));
            }

            for (idx, entry) in buf.history.iter().enumerate() {
                let prev_raw = buf
                    .history
                    .get(idx + 1)
                    .map(|h| h.content.as_str())
                    .unwrap_or("");
                let diff = history::compute_diff(prev_raw, &entry.content);
                let time_label = entry.timestamp.format("%b %d, %H:%M").to_string();
                card_specs.push((
                    idx + 1,
                    time_label,
                    diff.added,
                    diff.removed,
                    diff.lines,
                    false,
                    Some(entry.content.clone()),
                ));
            }
        }
    }
    let mut cards = Vec::new();
    for (idx, title, added, removed, lines, is_cur, restore) in card_specs {
        cards.push(render_diff_card(idx, title, added, removed, lines, is_cur, restore, cx));
    }

    v_flex()
        .w(px(300.0))
        .h_full()
        .bg(EnvyColors::bg_surface())
        .border_l_1()
        .border_color(EnvyColors::border_subtle())
        .p(px(14.0))
        .gap(px(10.0))
        .child(header)
        .child(
            v_flex()
                .id("history-scroll")
                .flex_1()
                .w_full()
                .overflow_y_scroll()
                .gap(px(10.0))
                .children(cards),
        )
}

fn render_diff_card(
    idx: usize,
    title: String,
    added: usize,
    removed: usize,
    lines: Vec<history::DiffLine>,
    is_current: bool,
    restore_content: Option<String>,
    cx: &mut Context<WorkspaceView>,
) -> impl IntoElement + use<> {
    let mut stat_parts = Vec::new();
    if added > 0 {
        stat_parts.push(format!("+{added}"));
    }
    if removed > 0 {
        stat_parts.push(format!("-{removed}"));
    }
    let stat = if stat_parts.is_empty() {
        "snapshot".into()
    } else {
        stat_parts.join(" ")
    };

    let mut diff_rows = Vec::new();
    for line in lines.into_iter().take(6) {
        let is_add = line.op == DiffOp::Add;
        diff_rows.push(
            h_flex()
                .w_full()
                .px(px(6.0))
                .py(px(3.0))
                .gap(px(6.0))
                .items_center()
                .bg(if is_add {
                    EnvyColors::diff_add_bg()
                } else {
                    EnvyColors::diff_del_bg()
                })
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(if is_add {
                            EnvyColors::diff_add()
                        } else {
                            EnvyColors::diff_del()
                        })
                        .child(if is_add { "+" } else { "-" }),
                )
                .child(
                    div()
                        .flex_1()
                        .text_xs()
                        .overflow_hidden()
                        .text_color(if is_add {
                            EnvyColors::diff_add()
                        } else {
                            EnvyColors::diff_del()
                        })
                        .child(line.text),
                ),
        );
    }

    v_flex()
        .w_full()
        .p(px(10.0))
        .gap(px(8.0))
        .rounded(px(6.0))
        .bg(if is_current {
            EnvyColors::bg_elevated()
        } else {
            EnvyColors::bg_app()
        })
        .border_1()
        .border_color(if is_current {
            EnvyColors::border_strong()
        } else {
            EnvyColors::border_subtle()
        })
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .items_center()
                        .child(div().text_xs().font_weight(gpui_kit::FontWeight::MEDIUM).text_color(EnvyColors::text_primary()).child(title))
                        .child(div().text_xs().text_color(EnvyColors::text_muted()).child(stat)),
                )
                .when_some(restore_content, |el, content| {
                    el.child(
                        div()
                            .id(("restore-ver", idx))
                            .w(px(24.0))
                            .h(px(24.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(5.0))
                            .bg(EnvyColors::bg_surface())
                            .border_1()
                            .border_color(EnvyColors::border_subtle())
                            .text_xs()
                            .text_color(EnvyColors::text_secondary())
                            .cursor_pointer()
                            .hover(|s| s.bg(EnvyColors::bg_hover()).text_color(EnvyColors::text_primary()))
                            .tooltip(|window, cx| Tooltip::new("Restore this version").build(window, cx))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(fp) = this.active_file.clone() {
                                    let new_doc = EnvDocument::parse(fp.clone(), &content);
                                    if let Some(buf) = this.buffers.get_mut(&fp) {
                                        buf.doc = new_doc;
                                        buf.dirty = true;
                                        let snap = buf.doc.lines.clone();
                                        buf.undo.push(snap);
                                    }
                                    this.sync_row_inputs(&fp, window, cx);
                                    cx.notify();
                                }
                            }))
                            .child(IconName::RotateCcw),
                    )
                }),
        )
        .when(!diff_rows.is_empty(), |el| {
            el.child(
                v_flex()
                    .w_full()
                    .gap(px(2.0))
                    .rounded(px(4.0))
                    .overflow_hidden()
                    .children(diff_rows),
            )
        })
}
