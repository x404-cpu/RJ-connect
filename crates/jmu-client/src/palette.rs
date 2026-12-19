//! One Dark / One Light inspired colors, including the gpui-component controls.
use gpui_kit::component::{ActiveTheme, Theme, ThemeMode};
use gpui_kit::{px, rgb, App, Hsla, Window};

pub fn apply(preference: &str, window: &mut Window, cx: &mut App) {
    let mode = match preference {
        "light" => ThemeMode::Light,
        "dark" => ThemeMode::Dark,
        _ => window.appearance().into(),
    };
    Theme::change(mode, Some(window), cx);
    let theme = Theme::global_mut(cx);
    let color = |light, dark| -> Hsla { rgb(if mode.is_dark() { dark } else { light }).into() };

    theme.font_family = "Microsoft YaHei UI".into();
    theme.font_size = px(15.);
    theme.radius = px(6.);
    theme.radius_lg = px(9.);
    theme.background = color(0xfafafa, 0x282c33);
    theme.foreground = color(0x383a42, 0xdce0e5);
    theme.muted = color(0xf0f1f4, 0x21252b);
    theme.muted_foreground = color(0x646d7b, 0xa3acbb);
    theme.border = color(0xdfe2e8, 0x3c424d);
    theme.title_bar = theme.muted;
    theme.title_bar_border = theme.border;
    theme.sidebar = theme.muted;
    theme.sidebar_border = theme.border;
    theme.popover = color(0xffffff, 0x303540);
    theme.popover_foreground = theme.foreground;
    theme.primary = color(0x236bb5, 0x74ade8);
    theme.primary_hover = color(0x1757ad, 0xa2cbfc);
    theme.primary_active = color(0x144e9d, 0x6fa8ec);
    theme.primary_foreground = color(0xffffff, 0x18202b);
    theme.accent = theme.primary.opacity(0.13);
    theme.accent_foreground = theme.primary;
    theme.ring = theme.primary;
    theme.caret = theme.primary;
    theme.selection = theme.primary.opacity(0.25);
    theme.input = color(0xcdd3dc, 0x48505d);
    theme.secondary = color(0xf0f2f6, 0x383e49);
    theme.secondary_hover = color(0xe6eaf0, 0x414855);
    theme.secondary_active = color(0xdce2eb, 0x494f5c);
    theme.secondary_foreground = theme.foreground;
    theme.switch = color(0xb3bac5, 0x525a68);
    theme.switch_thumb = color(0xffffff, 0xe9edf2);
    theme.success = color(0x16764c, 0x98c379);
    theme.warning = color(0xa45d09, 0xe5c07b);
    theme.danger = color(0xb12b42, 0xe98188);
    theme.danger_foreground = color(0xffffff, 0x24252a);
    theme.status_bar = theme.muted;
    theme.status_bar_border = theme.border;
    theme.sidebar_foreground = theme.muted_foreground;
    theme.sidebar_accent = theme.accent;
    theme.sidebar_accent_foreground = theme.primary;
    theme.group_box = theme.popover;
    theme.group_box_foreground = theme.foreground;
    theme.button_primary = theme.primary;
    theme.button_primary_hover = theme.primary_hover;
    theme.button_primary_active = theme.primary_active;
    theme.button_primary_foreground = theme.primary_foreground;
    theme.tokens = theme.colors.clone().into();
    Theme::sync_base(cx);
}

pub fn phase_color(phase: jmu_ipc::Phase, cx: &App) -> Hsla {
    use jmu_ipc::Phase::*;
    let t = cx.theme();
    match phase {
        Idle => t.muted_foreground,
        Online | Authenticated => t.success,
        Authenticating | Retrying => t.primary,
        Unplugged | InternetError | DnsError => t.warning,
        DaemonError | Rejected => t.danger,
    }
}
