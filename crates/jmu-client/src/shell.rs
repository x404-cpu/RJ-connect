mod adapters;
mod diagnostics;
mod home;
mod login;
mod logs;
mod settings;
mod widgets;
use palette::phase_color;
use std::time::Duration;

use gpui_kit::{div, prelude::*, px, App, Context, Div, Hsla, Timer, Window};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    h_flex,
    scroll::ScrollableElement,
    tooltip::Tooltip,
    v_flex, ActiveTheme, Disableable, Icon, IconName, Sizable, StyledExt, TitleBar,
};
use jmu_ipc::{Command, Phase, Snapshot};

use crate::{
    bridge::{self, Event},
    palette, set_visible, NAME,
};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Page {
    #[default]
    Home,
    Logs,
    Diagnostics,
    Settings,
    Adapters,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Home => "连接概览",
            Self::Logs => "运行日志",
            Self::Diagnostics => "网络诊断",
            Self::Settings => "设置",
            Self::Adapters => "选择网卡",
        }
    }

    fn icon(self) -> IconName {
        match self {
            Self::Home => IconName::LayoutDashboard,
            Self::Logs => IconName::SquareTerminal,
            Self::Diagnostics => IconName::Inspector,
            Self::Settings => IconName::Settings,
            Self::Adapters => IconName::Globe,
        }
    }
}

#[derive(Default)]
pub struct Client {
    page: Page,
    state: Snapshot,
    ready: bool,
    details: bool,
    wired: Option<[gpui_kit::Entity<gpui_kit::component::input::InputState>; 3]>,
    chosen_adapter: String,
    login: Option<login::Login>,
    logs: logs::Logs,
    message: Option<String>,
    update: Option<String>,
    checking_update: bool,
}

impl Client {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let client = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            let _ = client.update(cx, |view, cx| {
                if let Some(login) = &view.login {
                    login.remask(window, cx);
                }
            });
            set_visible(window, false);
            false
        });
        cx.observe_window_appearance(window, |view, window, cx| {
            palette::apply(&view.state.settings.theme, window, cx);
        })
        .detach();
        cx.spawn_in(window, async |view, cx| loop {
            Timer::after(Duration::from_millis(200)).await;
            while let Some(event) = bridge::poll() {
                if view
                    .update_in(cx, |view, window, cx| view.receive(event, window, cx))
                    .is_err()
                {
                    return;
                }
            }
        })
        .detach();
        Self::default()
    }

    fn receive(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::State(state) => {
                if self.state.settings.theme != state.settings.theme {
                    palette::apply(&state.settings.theme, window, cx);
                }
                self.ready = true;
                if self.state.daemon
                    && state.daemon
                    && self.state.service_mode != state.service_mode
                {
                    self.wired = None;
                    self.login = None;
                }
                let show_picker = state.needs_adapter && !self.state.needs_adapter;
                self.state = state;
                if show_picker {
                    self.choose_adapter(cx);
                    set_visible(window, true);
                }
                self.sync_login(window, cx);
            }
            Event::Show => set_visible(window, true),
            Event::OpenSettings => self.open(Page::Settings, window),
            Event::OpenDiagnostics => self.open(Page::Diagnostics, window),
            Event::CheckUpdate => {
                self.open(Page::Settings, window);
                self.check_updates(cx);
            }
            Event::Quit => cx.quit(),
            Event::Message(text) => {
                self.checking_update = false;
                self.message = Some(text);
            }
            Event::UpdateAvailable(version) => {
                self.checking_update = false;
                self.update = Some(version);
            }
            Event::NoUpdate => {
                self.checking_update = false;
                self.update = None;
                self.message = Some("当前已是最新版本".into());
            }
        }
        cx.notify();
    }

    fn open(&mut self, page: Page, window: &Window) {
        self.page = page;
        set_visible(window, true);
    }

    fn nav_item(&self, page: Page, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme();
        let active = page == self.page;
        h_flex()
            .id(("nav", page as usize))
            .size(px(38.))
            .justify_center()
            .rounded(px(8.))
            .cursor_pointer()
            .text_color(t.muted_foreground)
            .when(active, |item| item.bg(t.accent).text_color(t.primary))
            .when(!active, |item| {
                item.hover(|s| s.bg(t.secondary_hover).text_color(t.foreground))
            })
            .tooltip(move |window, cx| Tooltip::new(page.title()).build(window, cx))
            .child(Icon::new(page.icon()).size(px(19.)))
            .on_click(cx.listener(move |view, _, _, cx| {
                view.page = page;
                cx.notify();
            }))
    }

    fn rail(&self, cx: &mut Context<Self>) -> Div {
        v_flex()
            .w(px(56.))
            .h_full()
            .flex_shrink_0()
            .items_center()
            .py(px(12.))
            .gap_2()
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .bg(cx.theme().sidebar)
            .child(self.nav_item(Page::Home, cx))
            .child(self.nav_item(Page::Logs, cx))
            .child(self.nav_item(Page::Diagnostics, cx))
            .child(div().flex_1())
            .child(self.nav_item(Page::Settings, cx))
    }

    fn footer(&self, cx: &App) -> Div {
        let t = cx.theme();
        let (backend, color) = match (self.ready, self.state.daemon, self.state.service_mode) {
            (false, _, _) => ("正在连接后台", t.muted_foreground),
            (true, false, _) => ("后台不可用", t.danger),
            (_, _, true) => ("Windows 服务", t.success),
            (_, _, false) => ("用户模式", t.success),
        };
        h_flex()
            .h(px(27.))
            .flex_shrink_0()
            .gap_2()
            .px(px(15.))
            .bg(t.muted)
            .text_size(px(11.))
            .text_color(t.muted_foreground)
            .border_t_1()
            .border_color(t.border)
            .child(dot(color))
            .child(backend)
            .child(div().flex_1())
            .when_some(self.state.current.as_ref(), |el, adapter| {
                el.child(div().truncate().child(adapter.name.clone()))
                    .child(adapter.ipv4.clone())
                    .child(div().h(px(11.)).w(px(1.)).mx_1().bg(t.border))
            })
            .child(concat!("v", env!("CARGO_PKG_VERSION")))
    }

    fn message(&self, text: String, cx: &mut Context<Self>) -> Div {
        h_flex()
            .gap_2()
            .py_1()
            .px_3()
            .flex_shrink_0()
            .bg(cx.theme().accent)
            .child(Icon::new(IconName::Info).text_color(cx.theme().primary))
            .child(div().flex_1().min_w_0().child(text))
            .child(
                Button::new("dismiss")
                    .ghost()
                    .small()
                    .icon(IconName::Close)
                    .tooltip("关闭提示")
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.message = None;
                        cx.notify();
                    })),
            )
    }
}

fn dot(color: Hsla) -> Div {
    div().flex_shrink_0().rounded_full().size(px(7.)).bg(color)
}

impl Render for Client {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match self.page {
            Page::Logs => self.logs(window, cx).into_any_element(),
            page => {
                let content = match page {
                    Page::Adapters => self.adapters(cx),
                    Page::Diagnostics => self.diagnostics(cx),
                    Page::Settings => self.settings(cx),
                    _ => self.home(cx),
                };
                v_flex()
                    .id(("page", page as usize))
                    .min_h_0()
                    .flex_1()
                    .child(
                        div().overflow_y_scrollbar().child(
                            v_flex()
                                .items_center()
                                .w_full()
                                .child(v_flex().w_full().max_w(px(908.)).p(px(22.)).child(content)),
                        ),
                    )
                    .into_any_element()
            }
        };
        v_flex()
            .size_full()
            .text_size(px(13.))
            .text_color(cx.theme().foreground)
            .bg(cx.theme().background)
            .child(
                TitleBar::new().child(
                    h_flex()
                        .gap_2()
                        .child(div().font_semibold().child(NAME))
                        .child(
                            Icon::new(IconName::ChevronRight)
                                .small()
                                .text_color(cx.theme().muted_foreground),
                        )
                        .child(
                            div()
                                .text_color(cx.theme().muted_foreground)
                                .child(self.page.title()),
                        ),
                ),
            )
            .child(
                h_flex().flex_1().min_h_0().child(self.rail(cx)).child(
                    v_flex()
                        .flex_1()
                        .h_full()
                        .min_w_0()
                        .when_some(self.update.clone(), |el, version| {
                            el.child(self.update_banner(version, cx))
                        })
                        .when_some(self.message.clone(), |this, text| {
                            this.child(self.message(text, cx))
                        })
                        .child(body),
                ),
            )
            .child(self.footer(cx))
            .children(gpui_kit::component::Root::render_dialog_layer(window, cx))
    }
}
