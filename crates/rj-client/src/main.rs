#![windows_subsystem = "windows"]

mod bridge;
mod palette;
mod shell;

use gpui_kit::assets::Assets;
use gpui_kit::component::TitleBar;
use gpui_kit::{
    px, size, AppContext, Bounds, TaskExt, TitlebarOptions, Window, WindowBounds, WindowOptions,
};
#[cfg(windows)]
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindowAsync, SW_HIDE, SW_SHOW};

const NAME: &str = "Ruijie Connect";

// Keep the native window alive so
// closing to the tray preserves both the GPUI context and the event pump.
fn set_visible(window: &Window, visible: bool) {
    #[cfg(windows)]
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
    let tray = cfg!(windows) && std::env::args_os().any(|arg| arg == "--tray");
    bridge::start();
    gpui_kit::application().with_assets(Assets).run(move |cx| {
        gpui_kit::init(cx);
        gpui_kit::component::set_locale("zh-CN");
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

        gpui_kit::open_window(options, cx, |window, cx| {
            palette::apply("system", window, cx);
            cx.new(|cx| shell::Client::new(window, cx))
        })
        .detach_and_log_err(cx);
    });
}
