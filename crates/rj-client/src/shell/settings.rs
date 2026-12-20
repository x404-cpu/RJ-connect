use super::{widgets::*, *};
use gpui_kit::component::{
    button::ButtonGroup, dialog::DialogButtonProps, switch::Switch, Selectable, WindowExt,
};
use rj_ipc::Settings;

const THEMES: [(&str, &str); 3] = [("system", "跟随系统"), ("light", "浅色"), ("dark", "深色")];

fn row(name: &'static str, description: &str, control: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .w_full()
        .gap_3()
        .py(px(2.))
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
    window.open_alert_dialog(cx, move |dialog, _, _| {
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
    pub(super) fn check_updates(&mut self, cx: &mut Context<Self>) {
        if !self.checking_update {
            self.checking_update = true;
            self.message = None;
            bridge::send(Command::CheckUpdate);
            cx.notify();
        }
    }

    pub(super) fn update_banner(&self, version: String, cx: &mut Context<Self>) -> Div {
        h_flex()
            .flex_shrink_0()
            .gap_2()
            .px_3()
            .py_1()
            .bg(cx.theme().accent)
            .child(Icon::new(IconName::ArrowUp).text_color(cx.theme().primary))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .child(format!("发现新版本 {version}")),
            )
            .child(
                Button::new("later")
                    .ghost()
                    .small()
                    .label("稍后")
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.update = None;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("install")
                    .primary()
                    .small()
                    .label("更新")
                    .on_click(move |_, window, cx| {
                        let version = version.clone();
                        window.open_alert_dialog(cx, move |dialog, _, _| {
                            dialog
                                .title(format!("安装 {version}？"))
                                .child("将从 GitHub Releases 下载安装程序，安装时可能短暂断网。")
                                .confirm()
                                .button_props(
                                    DialogButtonProps::default()
                                        .ok_text("下载并安装")
                                        .cancel_text("取消"),
                                )
                                .on_ok(|_, _, _| {
                                    bridge::send(Command::InstallUpdate);
                                    true
                                })
                        });
                    }),
            )
    }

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
            .child(self.network_panel(cx))
            .child(
                GroupBox::new()
                    .id("settings-account")
                    .fill()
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
                GroupBox::new()
                    .id("settings-connection")
                    .fill()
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
                    .when(cfg!(windows), |el|el.child(divider(cx))
                    .child(row(
                        "以 Windows 服务运行",
                        "开机后可在登录 Windows 前认证",
                        Switch::new("service")
                            .checked(self.state.service_mode)
                            .disabled(!self.ready)
                            .on_click(|enabled, window, cx| confirm_mode(*enabled, window, cx)),
                        cx,
                    ))),
            )
            .child(
                GroupBox::new()
                    .id("settings-preferences")
                    .fill()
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
            .when(cfg!(windows), |el|el.child(
                GroupBox::new()
                    .id("settings-updates")
                    .fill()
                    .child(row(
                        "自动检查更新",
                        "从 GitHub Releases 检查新版本，安装前会询问",
                        self.toggle("update-check", |s| &mut s.update_check, cx),
                        cx,
                    ))
                    .child(divider(cx))
                    .child(row(
                        NAME,
                        concat!("当前版本  v", env!("CARGO_PKG_VERSION")),
                        Button::new("check-updates")
                            .small()
                            .loading(self.checking_update)
                            .disabled(self.checking_update)
                            .label(if self.checking_update {
                                "检查中"
                            } else {
                                "检查更新"
                            })
                            .on_click(cx.listener(|view, _, _, cx| view.check_updates(cx))),
                        cx,
                    )),
            ))
    }
}

impl Client {
    fn network_panel(&self, cx: &Context<Self>) -> GroupBox {
        use gpui_kit::component::input::{Input, InputState};
        let editable = self.state.daemon && (cfg!(target_os = "linux") || self.state.service_mode);
        let mut card = GroupBox::new().id("wired").fill().child(
            h_flex()
                .justify_between()
                .child(div().font_medium().child("有线网络配置"))
                .child(Tag::info().outline().small().child(if cfg!(windows) { "阿里公共 DNS · DoH" } else { "DNS · 223.5.5.5" })),
        );
        let names = ["静态 IPv4 地址", "子网掩码", "默认网关"];
        if let Some(fields) = &self.wired {
            card = card.child(
                Form::horizontal().label_width(px(110.)).children(
                    names
                        .into_iter()
                        .zip(fields)
                        .map(|(name, input)| Field::new().label(name).child(Input::new(input))),
                ),
            );
            card = card.child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("cancel-wired")
                            .small()
                            .label("取消")
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.wired = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("save-wired")
                            .small()
                            .primary()
                            .disabled(!editable)
                            .label("保存配置")
                            .on_click(cx.listener(|view, _, window, cx| {
                                let Some(inputs) = &view.wired else { return };
                                let mut s = view.state.settings.clone();
                                s.wired = std::array::from_fn(|i| {
                                    inputs[i].read(cx).value().trim().to_owned()
                                });
                                match s.static_prefix() {
                                    Ok(_) => {
                                        view.wired = None;
                                        view.message = None;
                                        view.save_preference(|old| old.wired = s.wired, window, cx);
                                    }
                                    result => {
                                        view.message = Some(
                                            result.err().unwrap_or("请填写三个网络参数").into(),
                                        );
                                        cx.notify();
                                    }
                                }
                            })),
                    ),
            );
        } else {
            let mut fields = h_flex().gap_3();
            for (name, value) in names.into_iter().zip(&self.state.settings.wired) {
                fields = fields.child(
                    v_flex()
                        .flex_1()
                        .gap_1()
                        .child(label(name, cx))
                        .child(value_or_empty(value)),
                );
            }
            card = card.child(fields).child(
                Button::new("edit-wired")
                    .small()
                    .disabled(!editable)
                    .label("编辑网络配置")
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.wired =
                            Some(view.state.settings.wired.clone().map(|v| {
                                cx.new(|cx| InputState::new(window, cx).default_value(v))
                            }));
                        cx.notify();
                    })),
            );
        }
        if cfg!(windows) && editable && self.state.phase.is_online() && self.wired.is_none()
            && !self.state.settings.wired[0].is_empty()
        {
            let [ip, mask, gateway] = &self.state.settings.wired;
            let applied = self.state.current.as_ref().is_some_and(|nic| {
                &nic.ipv4 == ip && &nic.mask == mask && &nic.gateway == gateway
            });
            card = card.child(label(if applied {
                "已核对 Windows 网卡地址、掩码和网关"
            } else {
                "当前网卡尚未匹配保存的配置，请查看运行日志或重新保存"
            }, cx));
        }
        card.child(label(
            if cfg!(target_os = "linux") {
                "认证后应用，断开后恢复原 DHCP 连接。全部留空可停用，重新连接后生效。"
            } else if editable {
                "认证成功后启用，在线修改后立即应用。断开后恢复 DHCP 和自动 DNS。"
            } else {
                "静态地址需要 Windows 服务模式。"
            },
            cx,
        ))
    }
}
