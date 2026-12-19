use super::theme::{EnvyColors, EnvyLayout, fluid_spring, sized_icon};
use super::{ActiveModal, DeleteTarget, WorkspaceView};
use gpui_kit::assets::IconName;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnimationExt, Context, InteractiveElement, IntoElement, ParentElement, SpringAnimation,
    StatefulInteractiveElement, Styled, div, px,
};

fn env_dot_color(filename: &str) -> gpui_kit::Hsla {
    let lower = filename.to_lowercase();
    if lower == ".env" {
        EnvyColors::diff_add()
    } else if lower.contains("prod") {
        EnvyColors::env_prod()
    } else {
        EnvyColors::text_muted()
    }
}

pub fn render_sidebar(view: &WorkspaceView, cx: &mut Context<WorkspaceView>) -> impl IntoElement {
    let mut proj_cards = Vec::new();

    for (p_idx, proj) in view.projects.iter().enumerate() {
        let is_collapsed = view.collapsed_projects.contains(&proj.root);
        let proj_root = proj.root.clone();
        let proj_name = proj.name.clone();
        let proj_root_create = proj.root.clone();
        let proj_name_create = proj.name.clone();
        let file_count = proj.files.len();

        let header = h_flex()
            .id(("proj-hdr", p_idx))
            .w_full()
            .h(px(26.0))
            .px(px(4.0))
            .justify_between()
            .items_center()
            .rounded(px(5.0))
            .cursor_pointer()
            .hover(|s| s.bg(EnvyColors::bg_hover()))
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.collapsed_projects.contains(&proj_root) {
                    this.collapsed_projects.remove(&proj_root);
                } else {
                    this.collapsed_projects.insert(proj_root.clone());
                }
                cx.notify();
            }))
            .child(
                h_flex()
                    .gap(px(6.0))
                    .items_center()
                    .overflow_hidden()
                    .child(sized_icon(
                        if is_collapsed {
                            IconName::ChevronRight
                        } else {
                            IconName::ChevronDown
                        },
                        12.0,
                    ))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(EnvyColors::text_primary())
                            .child(proj_name),
                    ),
            )
            .child(
                div()
                    .px(px(6.0))
                    .py(px(1.0))
                    .rounded(px(10.0))
                    .bg(EnvyColors::bg_elevated())
                    .text_xs()
                    .text_color(EnvyColors::text_muted())
                    .child(format!("{file_count}")),
            );

        let mut body_rows = Vec::new();
        for (f_idx, f) in proj.files.iter().enumerate() {
            let is_active = view.active_file.as_ref() == Some(&f.path);
            let is_hovered = view.hovered_file.as_ref() == Some(&f.path);
            let buf = view.buffers.get(&f.path);
            let is_dirty = buf.map(|b| b.dirty).unwrap_or(false);
            let var_count = buf.map(|b| b.doc.pairs().len()).unwrap_or(0);

            let f_path = f.path.clone();
            let f_path_hover = f.path.clone();
            let f_path_ren = f.path.clone();
            let f_name_ren = f.filename.clone();
            let f_path_del = f.path.clone();
            let f_name_del = f.filename.clone();
            let dot_color = env_dot_color(&f.filename);

            let row = h_flex()
                .id(("env-file", p_idx * 1000 + f_idx))
                .w_full()
                .h(px(26.0))
                .px(px(8.0))
                .justify_between()
                .items_center()
                .rounded(px(5.0))
                .cursor_pointer()
                .bg(if is_active {
                    EnvyColors::bg_elevated()
                } else {
                    gpui_kit::transparent_black()
                })
                .hover(|s| s.bg(EnvyColors::bg_hover()))
                .active(|s| s.opacity(0.85))
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered {
                        this.hovered_file = Some(f_path_hover.clone());
                    } else if this.hovered_file.as_ref() == Some(&f_path_hover) {
                        this.hovered_file = None;
                    }
                    cx.notify();
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.active_file = Some(f_path.clone());
                    this.autocomplete = None;
                    cx.notify();
                }))
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .items_center()
                        .overflow_hidden()
                        .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(dot_color))
                        .child(
                            div()
                                .text_xs()
                                .text_color(if is_active {
                                    EnvyColors::text_primary()
                                } else {
                                    EnvyColors::text_secondary()
                                })
                                .child(f.filename.clone()),
                        )
                        .when(is_dirty, |el| {
                            el.child(
                                div()
                                    .w(px(5.0))
                                    .h(px(5.0))
                                    .rounded_full()
                                    .bg(EnvyColors::accent_white()),
                            )
                        }),
                )
                .child(if is_hovered {
                    h_flex()
                        .gap(px(4.0))
                        .items_center()
                        .child(
                            div()
                                .id(("ren-file", p_idx * 1000 + f_idx))
                                .w(px(20.0))
                                .h(px(20.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(4.0))
                                .text_xs()
                                .text_color(EnvyColors::text_secondary())
                                .hover(|s| {
                                    s.bg(EnvyColors::bg_surface())
                                        .text_color(EnvyColors::text_primary())
                                })
                                .active(|s| s.opacity(0.75))
                                .tooltip(|window, cx| Tooltip::new("Rename file").build(window, cx))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.modal_input.update(cx, |inp, cx| {
                                        inp.set_value(f_name_ren.clone(), window, cx);
                                        inp.focus(window, cx);
                                    });
                                    this.modal = ActiveModal::RenameFile {
                                        old_path: f_path_ren.clone(),
                                        old_name: f_name_ren.clone(),
                                    };
                                    cx.notify();
                                }))
                                .child(sized_icon(IconName::Pencil, 12.0)),
                        )
                        .child(
                            div()
                                .id(("del-file", p_idx * 1000 + f_idx))
                                .w(px(20.0))
                                .h(px(20.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(4.0))
                                .bg(EnvyColors::danger_bg())
                                .border_1()
                                .border_color(EnvyColors::danger_border())
                                .text_xs()
                                .text_color(EnvyColors::danger())
                                .hover(|s| s.bg(EnvyColors::danger_border()))
                                .active(|s| s.opacity(0.75))
                                .tooltip(|window, cx| Tooltip::new("Delete file").build(window, cx))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.modal = ActiveModal::DeleteConfirm(DeleteTarget::EnvFile {
                                        path: f_path_del.clone(),
                                        filename: f_name_del.clone(),
                                    });
                                    cx.notify();
                                }))
                                .child(sized_icon(IconName::Trash, 12.0)),
                        )
                        .into_any_element()
                } else {
                    div()
                        .text_xs()
                        .text_color(EnvyColors::text_muted())
                        .child(format!("{var_count} vars"))
                        .into_any_element()
                });

            body_rows.push(row.into_any_element());
        }

        let add_ghost = h_flex()
            .id(("proj-add", p_idx))
            .w_full()
            .h(px(24.0))
            .px(px(8.0))
            .gap(px(5.0))
            .items_center()
            .rounded(px(5.0))
            .cursor_pointer()
            .text_xs()
            .text_color(EnvyColors::text_muted())
            .hover(|s| s.bg(EnvyColors::bg_hover()).text_color(EnvyColors::text_primary()))
            .active(|s| s.opacity(0.8))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.modal_input.update(cx, |inp, cx| {
                    inp.set_value(".env.local".to_string(), window, cx);
                    inp.focus(window, cx);
                });
                this.modal = ActiveModal::CreateFile {
                    project_root: proj_root_create.clone(),
                    project_name: proj_name_create.clone(),
                };
                cx.notify();
            }))
            .child(sized_icon(IconName::Plus, 12.0))
            .child("Add .env file");

        body_rows.push(add_ghost.into_any_element());

        let content_h = (proj.files.len() as f32) * 30.0 + 28.0;
        let accordion_body = v_flex()
            .w_full()
            .gap(px(4.0))
            .overflow_hidden()
            .children(body_rows)
            .with_spring(
                ("proj-accordion", p_idx),
                SpringAnimation::new(fluid_spring()).to(if is_collapsed { 0.0 } else { 1.0 }),
                move |this, t| {
                    let t = t.clamp(0.0, 1.0);
                    this.h(px(content_h * t)).opacity(t)
                },
            );

        let card = v_flex()
            .w_full()
            .bg(EnvyColors::bg_app())
            .border_1()
            .border_color(EnvyColors::border_subtle())
            .rounded(px(8.0))
            .p(px(8.0))
            .gap(if is_collapsed { px(0.0) } else { px(4.0) })
            .child(header)
            .child(accordion_body);

        proj_cards.push(card);
    }

    let sidebar_toolbar = h_flex()
        .w_full()
        .h(px(32.0))
        .px(px(12.0))
        .justify_between()
        .items_center()
        .border_b_1()
        .border_color(EnvyColors::border_pane())
        .child(
            div()
                .text_xs()
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_color(EnvyColors::text_muted())
                .child("PROJECTS"),
        )
        .child(
            h_flex()
                .gap(px(4.0))
                .items_center()
                .child(
                    div()
                        .id("sidebar-expand-all")
                        .w(px(24.0))
                        .h(px(24.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(5.0))
                        .cursor_pointer()
                        .text_color(EnvyColors::text_secondary())
                        .hover(|s| s.bg(EnvyColors::bg_hover()).text_color(EnvyColors::text_primary()))
                        .active(|s| s.opacity(0.75))
                        .tooltip(|window, cx| Tooltip::new("Expand all projects").build(window, cx))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.collapsed_projects.clear();
                            cx.notify();
                        }))
                        .child(sized_icon(IconName::ChevronsUpDown, 13.0)),
                )
                .child(
                    div()
                        .id("sidebar-collapse-all")
                        .w(px(24.0))
                        .h(px(24.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(5.0))
                        .cursor_pointer()
                        .text_color(EnvyColors::text_secondary())
                        .hover(|s| s.bg(EnvyColors::bg_hover()).text_color(EnvyColors::text_primary()))
                        .active(|s| s.opacity(0.75))
                        .tooltip(|window, cx| Tooltip::new("Collapse all projects").build(window, cx))
                        .on_click(cx.listener(|this, _, _, cx| {
                            for p in &this.projects {
                                this.collapsed_projects.insert(p.root.clone());
                            }
                            cx.notify();
                        }))
                        .child(sized_icon(IconName::ChevronsDownUp, 13.0)),
                ),
        );

    let status_text = if view.is_scanning {
        "Scanning...".into()
    } else {
        format!("{} projects · {} files", view.projects.len(), view.total_files)
    };

    v_flex()
        .w(px(view.sidebar_width))
        .h_full()
        .bg(EnvyColors::bg_surface())
        .rounded(px(EnvyLayout::PANE_RADIUS))
        .border_1()
        .border_color(EnvyColors::border_pane())
        .overflow_hidden()
        .child(sidebar_toolbar)
        .child(
            v_flex()
                .id("sidebar-scroll")
                .flex_1()
                .w_full()
                .overflow_y_scroll()
                .p(px(12.0))
                .gap(px(10.0))
                .children(proj_cards),
        )
        .child(
            h_flex()
                .w_full()
                .h(px(32.0))
                .px(px(12.0))
                .items_center()
                .border_t_1()
                .border_color(EnvyColors::border_subtle())
                .child(
                    div()
                        .text_xs()
                        .text_color(EnvyColors::text_muted())
                        .child(status_text),
                ),
        )
}
