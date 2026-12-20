use crate::storage::Profile;
use rj_core::{Error, Event};
#[cfg(windows)]
use std::{mem::size_of, ptr::null};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread::{self, JoinHandle},
};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, INVALID_HANDLE_VALUE},
    System::{Diagnostics::ToolHelp::*, Threading::CreateMutexW},
};
use zeroize::Zeroizing;

#[cfg(windows)]
fn legacy_client_running() -> bool {
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut item = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as _,
            ..Default::default()
        };
        let mut more = Process32FirstW(snapshot, &mut item);
        let mut found = false;
        while more != 0 {
            let end = item
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(item.szExeFile.len());
            let name = String::from_utf16_lossy(&item.szExeFile[..end]);
            if name.eq_ignore_ascii_case("jmusupplicant.exe")
                || name.eq_ignore_ascii_case("8021x.exe")
            {
                found = true;
                break;
            }
            more = Process32NextW(snapshot, &mut item);
        }
        CloseHandle(snapshot);
        found
    }
}

pub enum Signal {
    Auth(Event),
    End(Result<(), Error>),
}

pub struct Session {
    pub events: mpsc::Receiver<Signal>,
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Session {
    pub fn start(profile: &Profile, guid: String) -> Result<Self, &'static str> {
        #[cfg(windows)]
        let lock = {
            if legacy_client_running() {
                return Err("请先退出原锐捷客户端或旧版认证程序，避免同时登录。");
            }
            // The lifetime of this kernel handle spans the complete native call,
            // including cleanup. A service and a user daemon cannot log in together.
            let name = windows_sys::core::w!("Global\\RuijieConnect.Authentication");
            let lock = unsafe { CreateMutexW(null(), 0, name) };
            if lock.is_null() {
                return Err("认证已由另一个后台进程接管。");
            }
            if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
                unsafe {
                    CloseHandle(lock);
                }
                return Err("已有认证进程正在运行，请先断开原连接。");
            }
            lock as usize
        };
        let (tx, events) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let account = Zeroizing::new(profile.settings.account.clone());
        let password = Zeroizing::new(profile.password.clone());
        let service = profile.settings.service;
        let worker = thread::spawn(move || {
            let result =
                rj_core::authenticate(&guid, &account, &password, service, &flag, |event| {
                    let _ = tx.send(Signal::Auth(event));
                });
            #[cfg(windows)]
            unsafe {
                CloseHandle(lock as _);
            }
            let _ = tx.send(Signal::End(result));
        });
        Ok(Self {
            events,
            cancel,
            thread: Some(worker),
        })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
        if let Some(worker) = self.thread.take() {
            let _ = worker.join();
        }
    }
}

pub fn error_info(error: Error) -> (&'static str, bool) {
    match error {
        Error::Rejected => ("学校认证服务器拒绝登录，请检查账号、密码和服务。", false),
        Error::Timeout => ("未收到学校认证服务器的响应，请检查网卡和网线。", true),
        Error::Disconnected => ("校园网认证连接已中断。", true),
        Error::Adapter => ("所选以太网接口不可用，请重新选择。", false),
        Error::Driver if cfg!(target_os = "linux") => (
            "无法收发认证报文，请检查 rj-daemon 的 CAP_NET_RAW 权限。",
            false,
        ),
        Error::Driver => ("无法使用 Npcap，请检查驱动及访问权限。", false),
        Error::InvalidInput => ("账号和密码须各为 1 至 64 个 GBK 字节，请检查输入。", false),
        Error::Other => ("认证组件遇到异常，请运行网络诊断。", false),
    }
}
