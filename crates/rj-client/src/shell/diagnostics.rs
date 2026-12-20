use super::{widgets::*, *};

const CHECKS: [(&str, &str); 8] = [
    ("npcap", if cfg!(windows){"Npcap 驱动"}else{"原始套接字权限"}),
    ("link", "以太网连接"),
    ("auth", "802.1X 认证"),
    ("ip", "IPv4 配置"),
    ("gateway", "本地网关"),
    ("internet", "互联网连接"),
    ("dns", "DNS 解析"),
    ("quic", "UDP 与 QUIC"),
];

impl Client {
    pub(super) fn diagnostics(&self, cx: &mut Context<Self>) -> Div {
        let state = &self.state;
        let busy = state.diagnosing;
        let disabled = busy || !state.daemon;
        // Older services can still return retired checks.
        let visible = state
            .diagnostics
            .iter()
            .filter(|test| CHECKS.iter().any(|(id, _)| *id == test.id.as_str()));
        let completed = visible.clone().count();
        let passed = visible.filter(|test| test.ok).count();
        let summary = if busy {
            "正在检查有线网络，请稍候".to_owned()
        } else if completed == 0 {
            "可单独检查一项，或运行全部检查。导出的报告已脱敏。".to_owned()
        } else {
            format!(
                "已检查 {completed} 项，{passed} 项通过，{} 项需要关注",
                completed - passed
            )
        };
        let t = cx.theme();
        let rows = CHECKS.iter().enumerate().map(|(index, &(id, name))| {
            let result = state.diagnostics.iter().find(|item| item.id == id);
            let (icon, color, detail) = match result {
                Some(check) if check.ok => {
                    (IconName::CircleCheck, t.success, check.detail.as_str())
                }
                Some(check) => (IconName::TriangleAlert, t.warning, check.detail.as_str()),
                None => (IconName::Minus, t.muted_foreground, "未检查"),
            };
            h_flex()
                .px_3()
                .py(px(5.))
                .gap_3()
                .when(index > 0, |row| row.border_t_1().border_color(t.border))
                .child(Icon::new(icon).size(px(16.)).text_color(color))
                .child(div().w(px(107.)).flex_shrink_0().child(name))
                .child(label(detail, cx).min_w_0().flex_1())
                .child(
                    Button::new(("diagnose", index))
                        .ghost()
                        .small()
                        .label(if result.is_some() { "重试" } else { "检查" })
                        .disabled(disabled)
                        .on_click(move |_, _, _| {
                            bridge::send(Command::Diagnose {
                                id: Some(id.to_owned()),
                            })
                        }),
                )
        });

        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .gap_2()
                    .child(heading("网络诊断"))
                    .child(div().flex_1())
                    .child(
                        Button::new("export")
                            .label("导出报告")
                            .icon(IconName::ArrowDown)
                            .disabled(disabled || completed == 0)
                            .tooltip("将脱敏报告保存到下载文件夹")
                            .on_click(|_, _, _| bridge::send(Command::Export)),
                    )
                    .child(
                        Button::new("diagnose-all")
                            .primary()
                            .loading(busy)
                            .label(if busy { "检查中" } else { "全部检查" })
                            .disabled(disabled)
                            .on_click(|_, _, _| bridge::send(Command::Diagnose { id: None })),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .when(busy, |row| row.child(Spinner::new().small()))
                    .when(!busy && completed > 0, |row| {
                        let tag = if passed == completed {
                            Tag::success()
                        } else {
                            Tag::warning()
                        };
                        row.child(tag.small().child(format!("{passed}/{completed}")))
                    })
                    .child(label(summary, cx)),
            )
            .child(panel(cx).children(rows))
    }
}
