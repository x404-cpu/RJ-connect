use super::*;

pub(super) fn heading(text: &'static str) -> Div {
    div().text_size(px(19.)).font_semibold().child(text)
}

pub(super) fn panel(cx: &App) -> Div {
    v_flex()
        .w_full()
        .rounded(px(9.))
        .bg(cx.theme().popover)
        .border_1()
        .border_color(cx.theme().border)
}

pub(super) fn divider(cx: &App) -> Separator {
    Separator::horizontal().color(cx.theme().border)
}

pub(super) fn label(text: impl Into<String>, cx: &App) -> Div {
    div()
        .text_size(px(12.))
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

pub(super) fn value_or_empty(text: &str) -> String {
    if text.trim().is_empty() { "—" } else { text }.to_owned()
}

pub(super) fn service_name(service: u8) -> &'static str {
    SERVICES
        .get(service as usize)
        .copied()
        .unwrap_or("未知服务")
}

pub(super) const SERVICES: [&str; 4] = ["校园网", "联通", "移动", "电信"];
