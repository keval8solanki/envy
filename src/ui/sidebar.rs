use super::theme::EnvyColors;
use super::{ActiveModal, DeleteTarget, WorkspaceView};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, px,
};

pub fn render_sidebar(view: &WorkspaceView, cx: &mut Context<WorkspaceView>) -> impl IntoElement {
    let query = view.filter_query.trim().to_lowercase();

    let mut proj_elements = Vec::new();
    for (p_idx, proj) in view.projects.iter().enumerate() {
        let proj_matches = query.is_empty() || proj.name.to_lowercase().contains(&query);
        let matching_files: Vec<_> = proj
            .files
            .iter()
            .filter(|f| {
                if proj_matches {
                    return true;
                }
                if f.filename.to_lowercase().contains(&query) {
                    return true;
                }
                view.buffers
                    .get(&f.path)
                    .map(|b| {
                        b.doc
                            .pairs()
                            .iter()
                            .any(|(_, _, k, _)| k.to_lowercase().contains(&query))
                    })
                    .unwrap_or(false)
            })
            .collect();

        if matching_files.is_empty() && !proj_matches {
            continue;
        }

        let is_collapsed = view.collapsed_projects.contains(&proj.root) && query.is_empty();
        let proj_root = proj.root.clone();
        let proj_name = proj.name.clone();
        let proj_root_create = proj.root.clone();
        let proj_name_create = proj.name.clone();

        let header = h_flex()
            .id(("proj-hdr", p_idx))
            .w_full()
            .h(px(26.0))
            .px(px(6.0))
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
                    .child(
                        div()
                            .text_xs()
                            .text_color(EnvyColors::text_muted())
                            .child(if is_collapsed {
                                IconName::ChevronRight
                            } else {
                                IconName::ChevronDown
                            }),
                    )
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
                    .id(("proj-add", p_idx))
                    .p(px(3.0))
                    .rounded(px(4.0))
                    .text_xs()
                    .text_color(EnvyColors::text_secondary())
                    .hover(|s| s.bg(EnvyColors::bg_elevated()).text_color(EnvyColors::text_primary()))
                    .tooltip(|window, cx| Tooltip::new("New .env file").build(window, cx))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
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
                    .child(IconName::Plus),
            );

        let mut sec = v_flex().w_full().gap(px(2.0)).child(header);

        if !is_collapsed {
            for (f_idx, f) in matching_files.iter().enumerate() {
                let is_active = view.active_file.as_ref() == Some(&f.path);
                let is_hovered = view.hovered_file.as_ref() == Some(&f.path);
                let is_dirty = view.buffers.get(&f.path).map(|b| b.dirty).unwrap_or(false);
                let f_path = f.path.clone();
                let f_path_hover = f.path.clone();
                let f_path_ren = f.path.clone();
                let f_name_ren = f.filename.clone();
                let f_path_del = f.path.clone();
                let f_name_del = f.filename.clone();

                let row = h_flex()
                    .id(("env-file", p_idx * 1000 + f_idx))
                    .w_full()
                    .h(px(28.0))
                    .px(px(10.0))
                    .justify_between()
                    .items_center()
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .bg(if is_active {
                        EnvyColors::bg_elevated()
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .hover(|s| s.bg(EnvyColors::bg_hover()))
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
                    .when(is_hovered, |el| {
                        el.child(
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
                                        .hover(|s| s.bg(EnvyColors::bg_surface()).text_color(EnvyColors::text_primary()))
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
                                        .child(IconName::Pencil),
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
                                        .tooltip(|window, cx| Tooltip::new("Delete file").build(window, cx))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.modal = ActiveModal::DeleteConfirm(DeleteTarget::EnvFile {
                                                path: f_path_del.clone(),
                                                filename: f_name_del.clone(),
                                            });
                                            cx.notify();
                                        }))
                                        .child(IconName::Trash),
                                ),
                        )
                    });

                sec = sec.child(row);
            }
        }

        proj_elements.push(sec);
    }

    let refresh_label = view
        .last_refreshed_at
        .map(|t| format!("Last refresh {}", t.format("%b %d, %I:%M %p")))
        .unwrap_or_else(|| "Not refreshed yet".into());
    let status_text = if view.is_scanning {
        "Scanning...".into()
    } else {
        format!("{} files · {refresh_label}", view.total_files)
    };

    v_flex()
        .w(px(260.0))
        .h_full()
        .bg(EnvyColors::bg_surface())
        .border_r_1()
        .border_color(EnvyColors::border_subtle())
        .child(
            v_flex()
                .flex_1()
                .w_full()
                .overflow_hidden()
                .p(px(12.0))
                .gap(px(12.0))
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap(px(6.0))
                        .child(div().flex_1().child(Input::new(&view.filter_input))),
                )
                .child(
                    v_flex()
                        .id("sidebar-scroll")
                        .flex_1()
                        .w_full()
                        .overflow_y_scroll()
                        .gap(px(10.0))
                        .children(proj_elements),
                ),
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
