use gpui::{App, SharedString, px, rgb};
use gpui_kit::component::{Theme, ThemeMode};

// Values from the Soletrando design system in Penpot.
pub(crate) const CANVAS: u32 = 0x070707;
pub(crate) const SURFACE: u32 = 0x0e0e0e;
pub(crate) const RAISED: u32 = 0x161616;
pub(crate) const SELECTED: u32 = 0x202020;
pub(crate) const FIELD: u32 = 0x1b1b1b;
pub(crate) const BORDER: u32 = 0x2b2b2b;
pub(crate) const TEXT: u32 = 0xf5f5f5;
pub(crate) const SECONDARY: u32 = 0xb5b5b5;
pub(crate) const MUTED: u32 = 0x929292;
pub(crate) const ON_PRIMARY: u32 = 0x0d0d0d;
pub(crate) const RECORDING: u32 = 0xcf9290;
pub(crate) const SUCCESS: u32 = 0x8bb89d;
pub(crate) const WARNING: u32 = 0xc9ae7c;

pub(crate) const GAP: f32 = 8.0;
pub(crate) const INSET: f32 = 24.0;
pub(crate) const DESKTOP_MARGIN: f32 = 40.0;
pub(crate) const CONTROL_HEIGHT: f32 = 48.0;
pub(crate) const CONTROL_RADIUS: f32 = 10.0;
pub(crate) const CARD_RADIUS: f32 = 12.0;

pub(crate) const TITLE: f32 = 28.0;
pub(crate) const SUBTITLE: f32 = 20.0;
pub(crate) const BODY: f32 = 14.0;
pub(crate) const SMALL: f32 = 12.0;
pub(crate) const EYEBROW: f32 = 10.0;

pub(crate) fn init(cx: &mut App) {
    Theme::change(ThemeMode::Dark, None, cx);
    let font = detect_body_font(cx);
    let theme = Theme::global_mut(cx);
    theme.font_family = font;
    theme.font_size = px(BODY);
    theme.background = rgb(FIELD).into();
    theme.foreground = rgb(TEXT).into();
    theme.muted_foreground = rgb(MUTED).into();
    theme.input = rgb(BORDER).into();
    theme.title_bar_border = rgb(BORDER).into();
    theme.secondary_hover = rgb(SELECTED).into();
    theme.secondary_active = rgb(RAISED).into();
    theme.ring = rgb(MUTED).into();
    theme.radius = px(CONTROL_RADIUS);
    theme.shadow = false;
}

pub(crate) fn body_font(cx: &App) -> SharedString {
    Theme::global(cx).font_family.clone()
}

fn detect_body_font(cx: &App) -> SharedString {
    let fonts = cx.text_system().all_font_names();
    ["Inter", "Noto Sans", "Helvetica Neue", "sans-serif"]
        .into_iter()
        .find(|family| fonts.iter().any(|font| font.as_str() == *family))
        .unwrap_or(".SystemUIFont")
        .into()
}
