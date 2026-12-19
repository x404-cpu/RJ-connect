use super::{widgets::*, *};

fn duration(seconds: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

fn network_hint(phase: Phase) -> Option<&'static str> {
    match phase {
        Phase::DnsError => Some("校园网已认证，域名解析异常。请检查 DNS 解析。"),
        Phase::InternetError => Some("校园网已认证，外网探测未通过。请检查网关和互联网连接。"),
        Phase::Unplugged => Some("请插紧网线，并确认所选有线网卡已启用。"),
        _ => None,
    }
}

impl Client {
    pub(super) fn home(&self, cx: &mut Context<Self>) -> Div {
        v_flex()
            .gap(px(16.))
            .child(self.status(cx))
            .when_some(network_hint(self.state.phase), |el, hint| {
                el.child(
                    panel(cx).px(px(14.)).py(px(10.)).child(
                        h_flex()
                            .gap_2()
                            .child(div().flex_1().min_w_0().text_size(px(13.)).child(hint))
                            .child(
                                Button::new("home-diagnostics")
                                    .small()
                                    .ghost()
                                    .icon(IconName::Inspector)
                                    .label("网络诊断")
                                    .on_click(cx.listener(|view, _, _, cx| {
                                        view.page = Page::Diagnostics;
                                        cx.notify();
                                    })),
                            ),
                    ),
                )
            })
            .when(self.state.needs_adapter, |el| {
                el.child(
                    Button::new("choose-adapter")
                        .label("选择有线网卡")
                        .on_click(cx.listener(|view, _, _, cx| view.choose_adapter(cx))),
                )
            })
            .when_some(self.login.as_ref(), |el, login| {
                el.child(self.login_form(login, cx))
            })
            .when(self.login.is_none(), |el| el.child(self.details(cx)))
    }

    fn status(&self, cx: &mut Context<Self>) -> Div {
        let phase = self.state.phase;
        let color = phase_color(phase, cx);
        let icon = match phase {
            Phase::Authenticated | Phase::Online => IconName::CircleCheck,
            Phase::Authenticating | Phase::Retrying => IconName::LoaderCircle,
            Phase::Rejected | Phase::DaemonError => IconName::CircleX,
            Phase::Unplugged | Phase::DnsError | Phase::InternetError => IconName::TriangleAlert,
            Phase::Idle => IconName::Globe,
        };
        let title = if self.ready {
            phase.label()
        } else {
            "正在读取网络状态"
        };
        let note = if phase.is_online() {
            format!("本次在线  {}", duration(self.state.online_secs))
        } else if !self.ready {
            "正在连接认证服务".to_owned()
        } else if !self.state.detail.is_empty() {
            self.state.detail.clone()
        } else {
            match phase {
                Phase::Unplugged => "等待有线网络连接",
                Phase::Idle => "使用校园网账号登录有线网络",
                Phase::DaemonError => "请检查后台服务是否正在运行",
                Phase::Rejected => "请核对账号、密码和服务",
                _ => "正在等待认证服务器响应",
            }
            .to_owned()
        };
        let active = phase.is_online() || matches!(phase, Phase::Authenticating | Phase::Retrying);
        h_flex()
            .gap(px(14.))
            .child(
                h_flex()
                    .size(px(46.))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(color.opacity(0.13))
                    .justify_center()
                    .child(Icon::new(icon).size(px(25.)).text_color(color)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(div().font_semibold().text_size(px(21.)).child(title))
                    .child(label(note, cx)),
            )
            .when(active, |el| {
                el.child(
                    Button::new("disconnect")
                        .label(if phase.is_online() {
                            "断开"
                        } else {
                            "取消"
                        })
                        .on_click(|_, _, _| bridge::send(Command::Disconnect)),
                )
            })
            .when(phase.is_online(), |el| {
                el.child(
                    Button::new("reconnect")
                        .primary()
                        .label("重新连接")
                        .on_click(|_, _, _| bridge::send(Command::Reconnect)),
                )
            })
            .when(
                !active && self.state.daemon && self.state.has_password && self.login.is_none(),
                |el| {
                    el.child(
                        Button::new("connect")
                            .primary()
                            .label("连接")
                            .on_click(|_, _, _| bridge::send(Command::Connect)),
                    )
                },
            )
    }

    fn details(&self, cx: &mut Context<Self>) -> Div {
        let state = &self.state;
        let nic = state.current.as_ref().cloned().unwrap_or_default();
        let settings = &state.settings;

        panel(cx)
            .px(px(17.))
            .py(px(14.))
            .gap(px(13.))
            .child(
                h_flex()
                    .justify_between()
                    .child(div().font_semibold().text_size(px(14.)).child("连接信息"))
                    .child(div().flex_1())
                    .when(self.state.daemon, |el| {
                        el.child(
                            Button::new("edit-account")
                                .ghost()
                                .small()
                                .icon(IconName::CircleUser)
                                .label("修改账号")
                                .on_click(cx.listener(|view, _, window, cx| {
                                    view.start_login(true, window, cx)
                                })),
                        )
                    })
                    .child(div().mx_2().w(px(1.)).h(px(13.)).bg(cx.theme().border))
                    .child(
                        Button::new("details")
                            .small()
                            .ghost()
                            .icon(if self.details {
                                IconName::ChevronUp
                            } else {
                                IconName::ChevronDown
                            })
                            .label(if self.details {
                                "收起详情"
                            } else {
                                "更多详情"
                            })
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.details = !view.details;
                                cx.notify();
                            })),
                    ),
            )
            .child(divider(cx))
            .child(
                h_flex()
                    .gap_4()
                    .child(field("校园网账号", &settings.account, cx))
                    .child(field("服务", service_name(settings.service), cx)),
            )
            .child(
                h_flex()
                    .gap_4()
                    .child(field("网卡", &nic.name, cx))
                    .child(field("IPv4 地址", &nic.ipv4, cx)),
            )
            .child(
                h_flex()
                    .gap_4()
                    .child(field("最近心跳", &state.heartbeat, cx))
                    .child(field("认证方式", "802.1X", cx)),
            )
            .when(self.details, |panel| {
                panel
                    .child(divider(cx))
                    .child(
                        h_flex()
                            .gap_4()
                            .child(field("MAC 地址", &nic.mac, cx))
                            .child(field("子网掩码", &nic.mask, cx)),
                    )
                    .child(
                        h_flex()
                            .gap_4()
                            .child(field("默认网关", &nic.gateway, cx))
                            .child(field("DNS", &nic.dns, cx)),
                    )
                    .child(
                        h_flex()
                            .gap_4()
                            .child(field("上次认证", &state.last_auth, cx))
                            .child(field("重连次数", &state.retries.to_string(), cx)),
                    )
                    .child(h_flex().child(field("网卡描述", &nic.description, cx)))
            })
            .when(
                state.phase.is_online() && !state.detail.is_empty(),
                |panel| {
                    panel.child(divider(cx)).child(
                        h_flex()
                            .items_start()
                            .gap_2()
                            .child(label("服务消息", cx).w(px(72.)).flex_shrink_0())
                            .child(div().flex_1().min_w_0().child(state.detail.clone())),
                    )
                },
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{duration, network_hint, Phase};

    #[test]
    fn network_hints_distinguish_link_and_access_failures() {
        assert!(network_hint(Phase::DnsError).unwrap().contains("DNS"));
        assert!(network_hint(Phase::InternetError).unwrap().contains("网关"));
        assert!(network_hint(Phase::Unplugged).unwrap().contains("网线"));
        assert_eq!(network_hint(Phase::Online), None);
        assert_eq!(network_hint(Phase::Rejected), None);
    }

    #[test]
    fn elapsed_hours_do_not_wrap_at_midnight() {
        assert_eq!(duration(0), "00:00:00");
        assert_eq!(duration(90_005), "25:00:05");
    }
}
