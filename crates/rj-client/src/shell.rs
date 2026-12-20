mod adapters;
mod diagnostics;
mod home;
mod login;
mod logs;
mod settings;
mod widgets;
use palette::phase_color;
use std::time::Duration;

use gpui_kit::component::{
    alert::Alert,
    breadcrumb::Breadcrumb,
    button::{Button, ButtonVariants},
    description_list::DescriptionList,
    form::{Field, Form},
    group_box::{GroupBox, GroupBoxVariants},
    h_flex,
    scroll::ScrollableElement,
    separator::Separator,
    sidebar::{Sidebar, SidebarMenuItem},
    spinner::Spinner,
    status_bar::StatusBar,
    tag::Tag,
    tooltip::Tooltip,
    v_flex, ActiveTheme, Disableable, Icon, IconName, Sizable, StyledExt, TitleBar,
};
use gpui_kit::{div, prelude::*, px, App, Context, Div, Hsla, Window};
use rj_ipc::{Command, Phase, Snapshot};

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
        #[cfg(windows)]
        let client = cx.weak_entity();
        #[cfg(target_os="linux")]
        window.on_window_should_close(cx, |_,cx| {cx.quit();true});
        #[cfg(windows)]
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
            cx.background_executor().timer(Duration::from_millis(200)).await;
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

    fn rail(&self, cx: &Context<Self>) -> impl IntoElement {
        let item = |page: Page| {
            SidebarMenuItem::new(page.title())
                .id(("nav", page as usize))
                .icon(page.icon())
                .active(self.page == page)
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.page = page;
                    cx.notify();
                }))
        };
        Sidebar::new("navigation")
            .collapsed(true)
            .child(item(Page::Home))
            .child(item(Page::Logs))
            .child(item(Page::Diagnostics))
            .child(item(Page::Settings))
    }

    fn footer(&self, cx: &App) -> StatusBar {
        let t = cx.theme();
        let (backend, color) = match (self.ready, self.state.daemon, self.state.service_mode) {
            (false, _, _) => ("正在连接后台", t.muted_foreground),
            (true, false, _) => ("后台不可用", t.danger),
            (_, _, true) => ("Windows 服务", t.success),
            (_, _, false) => ("用户模式", t.success),
        };
        StatusBar::new()
            .bg(t.muted)
            .px_3()
            .left(dot(color))
            .left(backend)
            .when_some(self.state.current.as_ref(), |bar, adapter| {
                bar.right(div().truncate().child(adapter.name.clone()))
                    .right(adapter.ipv4.clone())
                    .right(Separator::vertical())
            })
            .right(concat!("v", env!("CARGO_PKG_VERSION")))
    }

    fn message(&self, text: String, cx: &Context<Self>) -> Alert {
        Alert::info("notice", text)
            .banner()
            .small()
            .on_close(cx.listener(|view, _, _, cx| {
                view.message = None;
                cx.notify();
            }))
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
            .child(TitleBar::new().child(Breadcrumb::new().child(NAME).child(self.page.title())))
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
    }
}
