use super::{widgets::*, *};
use gpui_kit::Entity;
use gpui_kit::component::{
    button::ButtonGroup,
    checkbox::Checkbox,
    input::{Input, InputEvent, InputState},
    Selectable,
};
use std::time::Instant;

pub(super) struct Login {
    account: Entity<InputState>,
    password: Entity<InputState>,
    service: u8,
    remember: bool,
    editing: bool,
    submitted: Option<Instant>,
}

impl Login {
    fn submitting(&self) -> bool {
        self.submitted
            .is_some_and(|start| start.elapsed() < Duration::from_millis(800))
    }

    pub(super) fn remask(&self, window: &mut Window, cx: &mut App) {
        self.password
            .update(cx, |password, cx| password.set_masked(true, window, cx));
    }
}

fn can_reuse_password(snapshot: &Snapshot, account: &str) -> bool {
    snapshot.has_password && !account.is_empty() && account == snapshot.settings.account
}

impl Client {
    pub(super) fn sync_login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.state.daemon {
            return;
        }
        // A status refresh must not overwrite a user editing the current account.
        if self.state.phase.is_online() {
            if self.login.as_ref().is_some_and(|login| !login.editing) {
                self.login = None;
            }
        } else if self.login.is_none()
            && (!self.state.has_password
                || self.state.settings.account.is_empty()
                || self.state.phase == Phase::Rejected)
        {
            self.start_login(false, window, cx);
        }
    }

    pub(super) fn start_login(
        &mut self,
        editing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let settings = &self.state.settings;
        let account = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("请输入校园网账号")
                .default_value(settings.account.clone())
        });
        let password = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(if self.state.has_password {
                    "留空沿用原密码"
                } else {
                    "请输入密码"
                })
                .masked(true)
        });
        cx.subscribe_in(
            &account,
            window,
            |view, _, event: &InputEvent, window, cx| {
                if let (Some(login), InputEvent::PressEnter { .. }) = (&view.login, event) {
                    login
                        .password
                        .update(cx, |field, cx| field.focus(window, cx));
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &password,
            window,
            |view, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) && view.page == Page::Home {
                    view.submit_login(window, cx);
                }
            },
        )
        .detach();

        self.login = Some(Login {
            account,
            password,
            service: settings.service,
            remember: settings.remember,
            editing,
            submitted: None,
        });
        if editing {
            self.page = Page::Home;
            cx.notify();
        }
    }

    fn submit_login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(login) = &mut self.login else { return };
        if !self.state.daemon || login.submitting() || self.state.phase == Phase::Authenticating {
            return;
        }

        let account = login.account.read(cx).value().trim().to_owned();
        let password = login.password.read(cx).value();
        if account.is_empty() {
            self.message = Some("请填写校园网账号".into());
            login
                .account
                .update(cx, |field, cx| field.focus(window, cx));
        } else if password.is_empty() && !can_reuse_password(&self.state, &account) {
            self.message = Some("请填写这个账号的密码".into());
            login
                .password
                .update(cx, |field, cx| field.focus(window, cx));
        } else {
            self.message = None;
            let mut settings = self.state.settings.clone();
            settings.account = account;
            settings.service = login.service;
            settings.remember = login.remember;
            if !settings.remember {
                settings.autoconnect = false;
            }
            login.remask(window, cx);
            login.submitted = Some(Instant::now());
            login.editing = false;
            bridge::send(Command::Save {
                settings,
                password: (!password.is_empty()).then(|| password.to_string()),
            });
            bridge::send(if self.state.phase.is_online() {
                Command::Reconnect
            } else {
                Command::Connect
            });
        }
        cx.notify();
    }

    pub(super) fn login_form(&self, login: &Login, cx: &mut Context<Self>) -> Div {
        let busy = self.state.phase == Phase::Authenticating || login.submitting();
        let service_buttons = SERVICES.iter().enumerate().map(|(index, &name)| {
            Button::new(("service", index))
                .label(name)
                .selected(login.service as usize == index)
                .on_click(cx.listener(move |view, _, _, cx| {
                    if let Some(form) = &mut view.login {
                        form.service = index as u8;
                        cx.notify();
                    }
                }))
        });
        panel(cx)
            .p(px(19.))
            .gap_4()
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        div()
                            .font_semibold()
                            .text_size(px(15.))
                            .child(if login.editing {
                                "修改账号"
                            } else {
                                "校园网认证"
                            }),
                    )
                    .child(
                        ButtonGroup::new("services")
                            .small()
                            .children(service_buttons),
                    ),
            )
            .child(
                h_flex()
                    .gap_4()
                    .child(
                        v_flex()
                            .min_w_0()
                            .flex_1()
                            .gap_2()
                            .child(label("校园网账号", cx))
                            .child(Input::new(&login.account).tab_index(1).cleanable(true)),
                    )
                    .child(
                        v_flex()
                            .min_w_0()
                            .flex_1()
                            .gap_2()
                            .child(label("密码", cx))
                            .child(Input::new(&login.password).tab_index(2).mask_toggle()),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Checkbox::new("remember")
                            .checked(login.remember)
                            .label("记住密码")
                            .on_click(cx.listener(|view, checked: &bool, _, cx| {
                                if let Some(form) = &mut view.login {
                                    form.remember = *checked;
                                    cx.notify();
                                }
                            })),
                    )
                    .child(div().flex_1())
                    .when(login.editing, |row| {
                        row.child(Button::new("cancel-edit").ghost().label("取消").on_click(
                            cx.listener(|view, _, _, cx| {
                                view.login = None;
                                view.message = None;
                                cx.notify();
                            }),
                        ))
                    })
                    .child(
                        Button::new("login")
                            .primary()
                            .w(px(116.))
                            .disabled(!self.state.daemon || busy)
                            .loading(busy)
                            .label(if busy {
                                "认证中"
                            } else if login.editing {
                                "保存并连接"
                            } else {
                                "连接校园网"
                            })
                            .on_click(
                                cx.listener(|view, _, window, cx| view.submit_login(window, cx)),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_password_is_only_valid_for_the_same_saved_account() {
        let mut state = Snapshot::default();
        state.settings.account = "one".into();
        assert!(!can_reuse_password(&state, "one"));
        state.has_password = true;
        assert!(can_reuse_password(&state, "one"));
        assert!(!can_reuse_password(&state, "two"));
        assert!(!can_reuse_password(&state, ""));
    }
}
