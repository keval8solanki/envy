use gpui_kit::{App, Hsla, rgb};
use gpui_kit::component::{Theme, ThemeMode};

pub struct EnvyColors;

impl EnvyColors {
    pub fn bg_app() -> Hsla { rgb(0x09090B).into() }
    pub fn bg_surface() -> Hsla { rgb(0x111113).into() }
    pub fn bg_elevated() -> Hsla { rgb(0x18181B).into() }
    pub fn bg_hover() -> Hsla { rgb(0x202024).into() }
    pub fn border_subtle() -> Hsla { rgb(0x27272A).into() }
    pub fn border_strong() -> Hsla { rgb(0x3F3F46).into() }
    pub fn text_primary() -> Hsla { rgb(0xFAFAFA).into() }
    pub fn text_secondary() -> Hsla { rgb(0xA1A1AA).into() }
    pub fn text_muted() -> Hsla { rgb(0x71717A).into() }
    pub fn accent_white() -> Hsla { rgb(0xFFFFFF).into() }
    pub fn accent_ink() -> Hsla { rgb(0x09090B).into() }
    pub fn danger() -> Hsla { rgb(0xEF4444).into() }
    pub fn danger_bg() -> Hsla { rgb(0x1C1012).into() }
    pub fn danger_border() -> Hsla { rgb(0x451A1E).into() }
    pub fn diff_add() -> Hsla { rgb(0x22C55E).into() }
    pub fn diff_add_bg() -> Hsla { rgb(0x0E1A12).into() }
    pub fn diff_del() -> Hsla { rgb(0xEF4444).into() }
    pub fn diff_del_bg() -> Hsla { rgb(0x1C1012).into() }
}

pub fn apply_monochrome_theme(cx: &mut App) {
    Theme::change(ThemeMode::Dark, None, cx);
    let theme = Theme::global_mut(cx);
    theme.background = EnvyColors::bg_app();
    theme.foreground = EnvyColors::text_primary();
    theme.border = EnvyColors::border_subtle();
    theme.input = EnvyColors::border_subtle();
    theme.secondary = EnvyColors::bg_surface();
    theme.secondary_foreground = EnvyColors::text_primary();
    theme.muted = EnvyColors::bg_surface();
    theme.muted_foreground = EnvyColors::text_muted();
    theme.accent = EnvyColors::bg_elevated();
    theme.accent_foreground = EnvyColors::text_primary();
    theme.primary = EnvyColors::accent_white();
    theme.primary_foreground = EnvyColors::accent_ink();
    theme.danger = EnvyColors::danger();
    theme.danger_foreground = EnvyColors::text_primary();
}
