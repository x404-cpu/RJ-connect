use super::{widgets::*, *};
use gpui_component::{
    button::ButtonGroup, dialog::DialogButtonProps, switch::Switch, Selectable, WindowExt,
};
use jmu_ipc::Settings;

const THEMES: [(&str, &str); 3] = [("system", "跟随系统"), ("light", "浅色"), ("dark", "深色")];

fn row(name: &'static str, description: &str, control: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .w_full()
        .gap_3()
        .px_4()
        .py(px(10.))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(div().font_medium().child(name))
                .when(!description.is_empty(), |el| {
                    el.child(label(description, cx))
                }),
        )
        .child(control)
}

fn confirm_mode(enabled: bool, window: &mut Window, cx: &mut App) {
    let mode = if enabled {
        "Windows 服务"
    } else {
        "用户模式"
    };
    window.open_dialog(cx, move |dialog, _, _| {
        dialog.title(format!("切换到{mode}？"))
            .child("切换会中断当前连接，并请求管理员授权。两种模式的账号、密码和配置分别保存在各自的 Windows 身份下，切换后可能需要重新登录。")
            .confirm()
            .button_props(DialogButtonProps::default().ok_text("确认切换").cancel_text("取消"))
            .on_ok(move |_, _, _| {
                bridge::send(Command::SetService { enabled });
                true
            })
    });
}

impl Client {
    fn save_preference(
        &mut self,
        change: impl FnOnce(&mut Settings),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.state.daemon {
            return;
        }
        let s = &mut self.state.settings;
        let old_theme = s.theme.clone();
        change(s);
        if old_theme != s.theme {
            palette::apply(&s.theme, window, cx);
        }
        bridge::send(Command::Save {
            settings: s.clone(),
            password: None,
        });
        cx.notify();
    }

    fn toggle(
        &self,
        id: &'static str,
        field: fn(&mut Settings) -> &mut bool,
        cx: &Context<Self>,
    ) -> Switch {
        let mut s = self.state.settings.clone();
        Switch::new(id)
            .checked(*field(&mut s))
            .disabled(!self.state.daemon)
            .on_click(cx.listener(move |view, on: &bool, window, cx| {
                view.save_preference(|s| *field(s) = *on, window, cx);
            }))
    }

    pub(super) fn settings(&self, cx: &mut Context<Self>) -> Div {
        let s = &self.state.settings;
        let disabled = !self.state.daemon;
        let account = if s.account.is_empty() {
            "尚未设置".to_owned()
        } else {
            format!("{}   /   {}", s.account, service_name(s.service))
        };
        let adapter = if s.adapter.is_empty() {
            "自动选择以太网".to_owned()
        } else {
            self.state
                .adapters
                .iter()
                .find(|nic| nic.guid == s.adapter)
                .map(|nic| nic.name.clone())
                .unwrap_or_else(|| "已选网卡不可用".to_owned())
        };
        let themes = THEMES.iter().map(|&(theme, name)| {
            Button::new(theme)
                .label(name)
                .selected(s.theme == theme)
                .disabled(disabled)
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.save_preference(|s| s.theme = theme.into(), window, cx);
                }))
        });

        v_flex()
            .gap_3()
            .child(heading("设置"))
            .child(
                panel(cx)
                    .child(row(
                        "校园网账号",
                        &account,
                        Button::new("edit")
                            .small()
                            .label("修改账号")
                            .disabled(disabled)
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.start_login(true, window, cx)
                            })),
                        cx,
                    ))
                    .child(divider(cx))
                    .child(row(
                        "有线网卡",
                        &adapter,
                        Button::new("adapter")
                            .small()
                            .label("选择网卡")
                            .disabled(disabled)
                            .on_click(cx.listener(|view, _, _, cx| view.choose_adapter(cx))),
                        cx,
                    )),
            )
            .child(
                panel(cx)
                    .child(row(
                        "启动后自动认证",
                        if s.remember {
                            ""
                        } else {
                            "请先在登录时勾选记住密码"
                        },
                        self.toggle("autoconnect", |s| &mut s.autoconnect, cx)
                            .disabled(disabled || !s.remember),
                        cx,
                    ))
                    .child(divider(cx))
                    .child(row(
                        "断线后自动重连",
                        "手动断开后保持离线",
                        self.toggle("reconnect", |s| &mut s.reconnect, cx),
                        cx,
                    ))
                    .child(divider(cx))
                    .child(row(
                        "以 Windows 服务运行",
                        "开机后可在登录 Windows 前认证",
                        Switch::new("service")
                            .checked(self.state.service_mode)
                            .disabled(!self.ready)
                            .on_click(|enabled, window, cx| confirm_mode(*enabled, window, cx)),
                        cx,
                    )),
            )
            .child(
                panel(cx)
                    .child(row(
                        "外观",
                        "",
                        ButtonGroup::new("theme").small().children(themes),
                        cx,
                    ))
                    .child(divider(cx))
                    .child(row(
                        "调试日志",
                        "记录更详细的认证状态，不记录密码或原始报文",
                        self.toggle("debug", |s| &mut s.debug, cx),
                        cx,
                    )),
            )
    }
}
