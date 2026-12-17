#![windows_subsystem = "windows"]

mod bridge;
mod palette;
mod shell;

use gpui::{
    px, size, AppContext, Application, Bounds, TitlebarOptions, Window, WindowBounds, WindowOptions,
};
use gpui_component::{Root, TitleBar};
use gpui_component_assets::Assets;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindowAsync, SW_HIDE, SW_SHOW};

const NAME: &str = "Ruijie Connect";

// App::hide is a no-op on Windows in GPUI 0.2. Keep the window alive so
// closing to the tray preserves both the GPUI context and the event pump.
fn set_visible(window: &Window, visible: bool) {
    if let Ok(RawWindowHandle::Win32(handle)) =
        HasWindowHandle::window_handle(window).map(|handle| handle.as_raw())
    {
        // SAFETY: the handle belongs to this live GPUI window. Queueing the
        // change avoids re-entering GPUI from inside the WM_CLOSE callback.
        unsafe {
            ShowWindowAsync(
                handle.hwnd.get() as _,
                if visible { SW_SHOW } else { SW_HIDE },
            );
        }
    }
    if visible {
        window.activate_window();
    }
}

fn main() {
    let tray = std::env::args_os().any(|arg| arg == "--tray");
    bridge::start();
    Application::new().with_assets(Assets).run(move |cx| {
        gpui_component::init(cx);
        gpui_component::set_locale("zh-CN");
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some(NAME.into()),
                ..TitleBar::title_bar_options()
            }),
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(760.), px(520.)),
                cx,
            ))),
            window_min_size: Some(size(px(618.), px(436.))),
            app_id: Some("RuijieConnect".into()),
            is_resizable: true,
            show: !tray,
            focus: !tray,
            ..Default::default()
        };

        cx.open_window(options, |window, cx| {
            palette::apply("system", window, cx);
            let client = cx.new(|cx| shell::Client::new(window, cx));
            cx.new(|cx| Root::new(client, window, cx))
        })
        .expect("无法打开 Ruijie Connect 窗口");
    });
}
