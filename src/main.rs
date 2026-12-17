mod env_file;
mod history;
mod references;
mod scanner;
mod settings;
mod ui;

use gpui_kit::component::Root;
use gpui_kit::{AppContext, Bounds, TaskExt, WindowBounds, WindowOptions, px, size};

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            ui::theme::apply_monochrome_theme(cx);
            ui::register_keybindings(cx);

            let bounds = Bounds::centered(None, size(px(1280.0), px(800.0)), cx);
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                cx,
                |window, cx| {
                    let view = cx.new(|cx| ui::WorkspaceView::new(window, cx));
                    cx.new(|cx| Root::new(view, window, cx))
                },
            )
            .detach_and_log_err(cx);
        });
}
