use super::{widgets::*, *};
use gpui_kit::component::empty::{Empty, EmptyHeader, EmptyTitle};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{uniform_list, ClipboardItem, Entity, UniformListScrollHandle};

#[derive(Default)]
pub(super) struct Logs {
    search: Option<Entity<InputState>>,
    frozen: Option<Vec<String>>,
    scroll: UniformListScrollHandle,
}

fn filter(lines: &[String], query: &str) -> Vec<String> {
    let query = query.trim().to_lowercase();
    lines
        .iter()
        .rev()
        .filter(|line| query.is_empty() || line.to_lowercase().contains(&query))
        .cloned()
        .collect()
}

impl Client {
    pub(super) fn logs(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let search = self.logs.search.get_or_insert_with(|| {
            let search = cx.new(|cx| InputState::new(window, cx).placeholder("搜索日志"));
            cx.subscribe(&search, |_, _, _: &InputEvent, cx| cx.notify())
                .detach();
            search
        });
        let lines = filter(
            self.logs.frozen.as_deref().unwrap_or(&self.state.logs),
            &search.read(cx).value(),
        );
        let paused = self.logs.frozen.is_some();
        let count = lines.len();
        let copy = Button::new("copy")
            .small()
            .icon(IconName::Copy)
            .label("复制")
            .tooltip("复制当前筛选的所有日志")
            .disabled(lines.is_empty())
            .on_click(cx.listener({
                let lines = lines.clone();
                move |view, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(lines.join("\r\n")));
                    view.message = Some("日志已复制到剪贴板".to_owned());
                    cx.notify();
                }
            }));
        let list = uniform_list("recent-log", count, move |range, _, cx| {
            range
                .map(|index| {
                    let text = &lines[index];
                    let t = cx.theme();
                    let color = if text.contains("ERROR") {
                        t.danger
                    } else if text.contains("WARN") {
                        t.warning
                    } else if text.contains("DEBUG") {
                        t.muted_foreground
                    } else {
                        t.foreground
                    };
                    let full = text.clone();
                    h_flex()
                        .h(px(30.))
                        .px_3()
                        .id(("line", index))
                        .hover(|s| s.bg(t.muted))
                        .text_size(px(12.))
                        .text_color(color)
                        .child(div().truncate().child(text.clone()))
                        .tooltip(move |window, cx| Tooltip::new(full.clone()).build(window, cx))
                })
                .collect()
        })
        .size_full()
        .track_scroll(&self.logs.scroll);

        v_flex()
            .flex_1()
            .min_h_0()
            .p(px(22.))
            .gap_3()
            .child(
                h_flex()
                    .gap_2()
                    .child(heading("运行日志"))
                    .child(div().flex_1())
                    .child(
                        div().w(px(172.)).child(
                            Input::new(search)
                                .small()
                                .prefix(IconName::Search)
                                .cleanable(true),
                        ),
                    )
                    .child(
                        Button::new("pause")
                            .small()
                            .label(if paused {
                                "继续刷新"
                            } else {
                                "暂停刷新"
                            })
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.logs.frozen = if view.logs.frozen.is_some() {
                                    None
                                } else {
                                    Some(view.state.logs.clone())
                                };
                                cx.notify();
                            })),
                    )
                    .child(copy),
            )
            .child(
                panel(cx)
                    .relative()
                    .overflow_hidden()
                    .flex_1()
                    .min_h_0()
                    .when(count > 0, |panel| {
                        panel.child(list).vertical_scrollbar(&self.logs.scroll)
                    })
                    .when(count == 0, |panel| {
                        panel
                            .items_center()
                            .justify_center()
                            .child(Empty::new().header(
                                EmptyHeader::new().title(EmptyTitle::new().child("暂无匹配日志")),
                            ))
                    }),
            )
            .child(
                h_flex()
                    .justify_between()
                    .child(label(format!("共 {count} 条，最新记录在前"), cx))
                    .child(label("保留 7 天，每天最多 10 MB", cx)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::filter;
    #[test]
    fn filters_newest_first_and_ignores_case() {
        let logs = ["INFO 未连接", "WARN 等待", "INFO 已连接"].map(str::to_owned);
        assert_eq!(filter(&logs, " info "), ["INFO 已连接", "INFO 未连接"]);
        assert_eq!(filter(&logs, "等待"), ["WARN 等待"]);
    }
}
