use super::{emit, send, wide, Command, Event};
use jmu_ipc::{Phase, Snapshot};
use std::{
    mem::size_of,
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicIsize, AtomicU32, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
    UI::{Shell::*, WindowsAndMessaging::*},
};

const CLASS: &str = "RuijieConnect.Tray.v1";
const ICON: u32 = WM_APP + 1;
const SHOW: u32 = WM_APP + 2;
const QUIT: u32 = WM_APP + 3;
static HWND_TRAY: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static STATUS: Mutex<Phase> = Mutex::new(Phase::Idle);

pub fn existing(shutdown: bool) -> bool {
    unsafe {
        // Keep the mutex handle until process termination.
        let mutex = CreateMutexW(null(), 0, wide(r"Local\RuijieConnect.Client").as_ptr());
        if shutdown || (!mutex.is_null() && GetLastError() == ERROR_ALREADY_EXISTS) {
            for _ in 0..15 {
                let hwnd = FindWindowW(wide(CLASS).as_ptr(), null());
                if !hwnd.is_null() {
                    if shutdown || !std::env::args_os().any(|a| a == "--tray") {
                        PostMessageW(hwnd, if shutdown { QUIT } else { SHOW }, 0, 0);
                    }
                    return true;
                }
                if shutdown {
                    break;
                }
                std::thread::sleep(Duration::from_millis(60));
            }
            return true;
        }
    }
    false
}

fn put(target: &mut [u16], s: &str) {
    let limit = target.len() - 1;
    for (out, input) in target.iter_mut().take(limit).zip(s.encode_utf16()) {
        *out = input;
    }
}

fn data() -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as _,
        hWnd: HWND_TRAY.load(Ordering::Acquire) as _,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: ICON,
        hIcon: unsafe { LoadIconW(null_mut(), IDI_APPLICATION) },
        ..Default::default()
    };
    put(
        &mut data.szTip,
        &format!("Ruijie Connect · {}", STATUS.lock().unwrap().label()),
    );
    data
}

fn add() {
    unsafe {
        Shell_NotifyIconW(NIM_ADD, &data());
    }
}

pub fn remove() {
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &data());
    }
}

pub fn change(phase: Phase, notice: Option<&str>) {
    *STATUS.lock().unwrap() = phase;
    let mut info = data();
    if let Some(text) = notice {
        info.uFlags |= NIF_INFO;
        info.dwInfoFlags = NIIF_INFO;
        put(&mut info.szInfoTitle, "Ruijie Connect");
        put(&mut info.szInfo, text);
    }
    unsafe {
        Shell_NotifyIconW(NIM_MODIFY, &info);
    }
}

unsafe fn menu(hwnd: HWND) {
    let popup = CreatePopupMenu();
    if popup.is_null() {
        return;
    }
    let phase = *STATUS.lock().unwrap();
    AppendMenuW(popup, MF_GRAYED, 0, wide(phase.label()).as_ptr());
    for (id, label) in [
        (1, "打开主窗口"),
        (0, ""),
        (2, "连接"),
        (3, "断开"),
        (4, "重新连接"),
        (0, ""),
        (5, "网络诊断"),
        (6, "设置"),
        (7, "检查更新"),
        (0, ""),
        (8, "退出界面，保持连接"),
        (9, "断开并退出"),
    ] {
        let flags = if id == 0 {
            MF_SEPARATOR
        } else if id == 2 && phase.is_online() {
            MF_GRAYED
        } else {
            MF_STRING
        };
        AppendMenuW(popup, flags, id, wide(label).as_ptr());
    }
    let mut point = POINT::default();
    GetCursorPos(&mut point);
    SetForegroundWindow(hwnd);
    let id = TrackPopupMenu(
        popup,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        point.x,
        point.y,
        0,
        hwnd,
        null(),
    );
    DestroyMenu(popup);
    PostMessageW(hwnd, WM_NULL, 0, 0);
    match id {
        1 => emit(Event::Show),
        2 => send(Command::Connect),
        3 => send(Command::Disconnect),
        4 => send(Command::Reconnect),
        5 => emit(Event::OpenDiagnostics),
        6 => emit(Event::OpenSettings),
        7 => emit(Event::CheckUpdate),
        8 => send(Command::Quit),
        9 => send(Command::DisconnectAndQuit),
        _ => {}
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        ICON if l as u32 == WM_LBUTTONDBLCLK => emit(Event::Show),
        ICON if l as u32 == WM_RBUTTONUP => menu(hwnd),
        SHOW => emit(Event::Show),
        QUIT => send(Command::Quit),
        WM_ENDSESSION if w != 0 => remove(),
        other if other != 0 && other == TASKBAR_CREATED.load(Ordering::Relaxed) => add(),
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    0
}

pub fn run() {
    unsafe {
        let name = wide(CLASS);
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            hInstance: instance,
            lpszClassName: name.as_ptr(),
            lpfnWndProc: Some(window_proc),
            ..Default::default()
        };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(
            0,
            name.as_ptr(),
            name.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            emit(Event::Show);
            emit(Event::Message("无法创建系统托盘窗口".into()));
            return;
        }
        HWND_TRAY.store(hwnd as isize, Ordering::Release);
        TASKBAR_CREATED.store(
            RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
            Ordering::Relaxed,
        );
        add();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[derive(Default)]
pub struct Notices {
    last: Option<Phase>,
    recovering: bool,
    last_failure: Option<Instant>,
}

impl Notices {
    pub fn next(&mut self, state: &Snapshot) -> Option<&'static str> {
        use Phase::*;
        let phase = state.phase;
        let last = self.last.replace(phase)?;
        if phase == Idle {
            self.recovering = false;
        }
        if phase == Unplugged && last != Unplugged {
            self.recovering |= last.is_online() || last == Retrying;
            return Some("网线已拔出，请检查网线是否松动。");
        }
        if phase == Retrying && last.is_online() {
            self.recovering = true;
            return Some("校园网连接已断开，正在重新连接。");
        }
        if self.recovering && phase.is_online() {
            self.recovering = false;
            self.last_failure = None;
            return Some("校园网已重新连接。");
        }
        if phase == Retrying
            && state.retries >= 3
            && self
                .last_failure
                .is_none_or(|at| at.elapsed() > Duration::from_secs(300))
        {
            self.last_failure = Some(Instant::now());
            return Some("多次重连失败，请检查网线和认证设置。");
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn notify_only_on_cable_and_recovery_transitions() {
        let mut n = Notices::default();
        let mut s = Snapshot::default();
        assert!(n.next(&s).is_none());
        s.phase = Phase::Online;
        assert!(n.next(&s).is_none());
        s.phase = Phase::Unplugged;
        assert!(n.next(&s).is_some());
        assert!(n.next(&s).is_none());
        s.phase = Phase::Online;
        assert!(n.next(&s).is_some());
        s.phase = Phase::Idle;
        assert!(n.next(&s).is_none());
        s.phase = Phase::Retrying;
        s.retries = 3;
        assert!(n.next(&s).is_some());
        assert!(n.next(&s).is_none());
    }
}
