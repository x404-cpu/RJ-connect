use super::{widgets::*, *};

impl Client {
    pub(super) fn choose_adapter(&mut self, cx: &mut Context<Self>) {
        self.chosen_adapter = self.state.settings.adapter.clone();
        self.page = Page::Adapters;
        cx.notify();
    }

    pub(super) fn adapters(&self, cx: &mut Context<Self>) -> Div {
        let t = cx.theme();
        let selected = &self.chosen_adapter;
        let valid = selected.is_empty() || self.state.adapters.iter().any(|a| a.guid == *selected);
        let auto = self.state.needs_adapter;
        let reconnect = self.state.has_password && (auto || self.state.phase.is_online());
        let primary = if reconnect {
            "保存并连接"
        } else {
            "保存"
        };
        v_flex()
            .gap_4()
            .child(
                h_flex()
                    .justify_between()
                    .child(heading("选择有线网卡"))
                    .child(
                        Button::new("refresh-adapters")
                            .label("刷新")
                            .small()
                            .on_click(|_, _, _| bridge::send(Command::Status)),
                    ),
            )
            .child(label(
                if auto {
                    "自动选择未能完成认证，请确认网线已连接并选择校园网接口。"
                } else {
                    "默认优先使用已连接的以太网接口。手动选择后，将固定使用该网卡。"
                },
                cx,
            ))
            .child(
                panel(cx)
                    .overflow_hidden()
                    .child(
                        h_flex()
                            .id("auto-adapter")
                            .gap_3()
                            .px_4()
                            .py_3()
                            .cursor_pointer()
                            .hover(|s| s.bg(t.muted))
                            .child(Icon::new(IconName::Globe).text_color(t.primary))
                            .child(div().flex_1().child("自动选择"))
                            .when(selected.is_empty(), |el| {
                                el.child(Icon::new(IconName::Check).text_color(t.primary))
                            })
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.chosen_adapter.clear();
                                cx.notify();
                            })),
                    )
                    .children(
                        self.state
                            .adapters
                            .iter()
                            .enumerate()
                            .map(|(index, adapter)| {
                                let guid = adapter.guid.clone();
                                h_flex()
                                    .id(("adapter", index))
                                    .gap_3()
                                    .px_4()
                                    .py_3()
                                    .cursor_pointer()
                                    .border_t_1()
                                    .border_color(t.border)
                                    .hover(|s| s.bg(t.muted))
                                    .child(dot(if adapter.up {
                                        t.success
                                    } else {
                                        t.muted_foreground
                                    }))
                                    .child(
                                        v_flex()
                                            .min_w_0()
                                            .flex_1()
                                            .gap_1()
                                            .child(div().truncate().child(adapter.name.clone()))
                                            .child(label(&adapter.description, cx).truncate()),
                                    )
                                    .child(label(
                                        if adapter.up {
                                            value_or_empty(&adapter.ipv4)
                                        } else {
                                            "网线未连接".to_owned()
                                        },
                                        cx,
                                    ))
                                    .when(*selected == guid, |el| {
                                        el.child(Icon::new(IconName::Check).text_color(t.primary))
                                    })
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        view.chosen_adapter = guid.clone();
                                        cx.notify();
                                    }))
                            }),
                    ),
            )
            .when(self.state.adapters.is_empty(), |el| {
                el.child(label("没有找到有线网卡，请检查驱动及 Npcap 状态。", cx))
            })
            .child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .child(
                        Button::new("adapter-back")
                            .label("取消")
                            .ghost()
                            .on_click(cx.listener(move |view, _, _, cx| {
                                view.page = if auto { Page::Home } else { Page::Settings };
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("adapter-save")
                            .primary()
                            .label(primary)
                            .disabled(!self.state.daemon || !valid)
                            .on_click(cx.listener(move |view, _, _, cx| {
                                let mut settings = view.state.settings.clone();
                                settings.adapter = view.chosen_adapter.clone();
                                bridge::send(Command::Save {
                                    settings,
                                    password: None,
                                });
                                if reconnect {
                                    bridge::send(Command::Reconnect);
                                }
                                view.page = Page::Home;
                                cx.notify();
                            })),
                    ),
            )
    }
}
