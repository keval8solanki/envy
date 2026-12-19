use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Theme, ThemeMode};
use gpui_kit::{App, Hsla, SpringConfig, Styled, px, rgb};

pub struct EnvyColors;

impl EnvyColors {
    pub fn bg_app() -> Hsla { rgb(0x09090B).into() }
    pub fn bg_editor() -> Hsla { rgb(0x0D0D10).into() }
    pub fn bg_input() -> Hsla { rgb(0x121215).into() }
    pub fn bg_surface() -> Hsla { rgb(0x111113).into() }
    pub fn bg_control() -> Hsla { rgb(0x16161A).into() }
    pub fn bg_elevated() -> Hsla { rgb(0x1D1D22).into() }
    pub fn bg_hover() -> Hsla { rgb(0x202024).into() }
    pub fn border_pane() -> Hsla { rgb(0x222227).into() }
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
    pub fn env_prod() -> Hsla { rgb(0xF59E0B).into() }
}

pub struct EnvyLayout;

impl EnvyLayout {
    pub const TOPBAR_H: f32 = 48.0;
    pub const BENTO_PAD: f32 = 8.0;
    pub const PANE_RADIUS: f32 = 10.0;

    pub const BTN_SM_H: f32 = 28.0;
    pub const BTN_SM_ICON: f32 = 14.0;
    pub const BTN_SM_RADIUS: f32 = 6.0;

    pub const BTN_MD_H: f32 = 32.0;
    pub const BTN_MD_ICON: f32 = 16.0;
    pub const BTN_MD_RADIUS: f32 = 8.0;

    pub const MOTION_ROW_MS: u64 = 160;
    pub const MOTION_MODAL_MS: u64 = 180;
    pub const MOTION_PANEL_MS: u64 = 220;
}

/// Smooth, critically-damped spring for panels, drawers, and accordions.
pub fn fluid_spring() -> SpringConfig {
    SpringConfig::new(380.0, 38.0, 1.0)
}

/// Renders an icon sized to maintain the 1:2 icon-to-container ratio.
pub fn sized_icon(name: IconName, size: f32) -> Icon {
    Icon::new(name).w(px(size)).h(px(size))
}

pub fn icon_sm(name: IconName) -> Icon {
    sized_icon(name, EnvyLayout::BTN_SM_ICON)
}

pub fn icon_md(name: IconName) -> Icon {
    sized_icon(name, EnvyLayout::BTN_MD_ICON)
}

pub fn apply_monochrome_theme(cx: &mut App) {
    Theme::change(ThemeMode::Dark, None, cx);
    let theme = Theme::global_mut(cx);
    theme.background = EnvyColors::bg_app();
    theme.foreground = EnvyColors::text_primary();
    theme.border = EnvyColors::border_subtle();
    theme.input = EnvyColors::border_pane();
    theme.ring = EnvyColors::border_strong();
    theme.radius = px(EnvyLayout::BTN_MD_RADIUS);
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
