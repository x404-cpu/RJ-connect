use rj_ipc::{pipe, Command, Phase, Reply, Snapshot};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::{
    env,
    io::{self, Write},
    path::PathBuf,
    sync::{mpsc, Mutex, OnceLock},
    thread,
    time::{Duration, Instant, SystemTime},
};
#[cfg(windows)]
use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::*, UI::Shell::*};
use zeroize::Zeroize;

#[cfg(windows)]
#[path = "tray.rs"]
mod tray;
#[cfg(windows)]
#[path = "update.rs"]
mod update;

#[cfg(windows)]
static OFFER: Mutex<Option<String>> = Mutex::new(None);
#[cfg(windows)]
static UPDATING: Mutex<()> = Mutex::new(());

#[cfg(windows)]
fn check_release(manual: bool) {
    thread::spawn(move || {
        let Ok(_check) = UPDATING.try_lock() else {
            if manual {
                emit(Event::Message("正在检查或下载更新，请稍候。".into()));
            }
            return;
        };
        match update::check() {
            Ok(Some(v)) => {
                *OFFER.lock().unwrap() = Some(v.clone());
                emit(Event::UpdateAvailable(v));
            }
            Ok(None) if manual => emit(Event::NoUpdate),
            Err(e) if manual => emit(Event::Message(e)),
            _ => {}
        }
    });
}

#[cfg(windows)]
fn install_release() {
    thread::spawn(|| {
        let Ok(_check) = UPDATING.try_lock() else {
            return;
        };
        let Some(version) = OFFER.lock().unwrap().clone() else {
            return;
        };
        emit(Event::Message("正在下载并校验安装程序…".into()));
        match update::install(&version) {
            Ok(()) => emit(Event::Quit),
            Err(e) => emit(Event::Message(e)),
        }
    });
}

#[allow(clippy::large_enum_variant)]
pub enum Event {
    State(Snapshot),
    Show,
    OpenSettings,
    OpenDiagnostics,
    CheckUpdate,
    Quit,
    Message(String),
    UpdateAvailable(String),
    NoUpdate,
}

struct Bus {
    commands: mpsc::Sender<Command>,
    events: mpsc::Sender<Event>,
    incoming: Mutex<mpsc::Receiver<Event>>,
}
static BUS: OnceLock<Bus> = OnceLock::new();

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn send(command: Command) {
    let _ = BUS.get().unwrap().commands.send(command);
}

fn emit(event: Event) {
    #[cfg(windows)]
    if matches!(event, Event::Quit) {
        tray::remove();
    }
    let _ = BUS.get().unwrap().events.send(event);
}

pub fn poll() -> Option<Event> {
    BUS.get()?.incoming.lock().ok()?.try_recv().ok()
}

pub fn start() {
    let shutdown = env::args_os().any(|a| a == "--shutdown");
    #[cfg(windows)]
    if tray::existing(shutdown) {
        if shutdown {
            let _ = request(false, &Command::DisconnectAndQuit);
        }
        std::process::exit(0);
    }
    #[cfg(target_os = "linux")]
    if shutdown {
        std::process::exit(if request(false, &Command::DisconnectAndQuit).is_ok() {
            0
        } else {
            1
        });
    }
    let (commands, rx) = mpsc::channel();
    let (events, incoming) = mpsc::channel();
    BUS.set(Bus {
        commands,
        events,
        incoming: Mutex::new(incoming),
    })
    .ok()
    .unwrap();
    #[cfg(windows)]
    thread::spawn(tray::run);
    thread::spawn(move || run(rx));
}

fn daemon() -> io::Result<PathBuf> {
    Ok(env::current_exe()?.with_file_name(if cfg!(windows) {
        "rj-daemon.exe"
    } else {
        "rj-daemon"
    }))
}

fn start_user() -> io::Result<()> {
    let mut process = std::process::Command::new(daemon()?);
    #[cfg(windows)]
    process.creation_flags(CREATE_NO_WINDOW);
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        process.process_group(0);
    }
    let mut child = process.arg("--user").spawn()?;
    thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(windows)]
fn set_service(enable: bool) -> io::Result<()> {
    let sid = pipe::current_sid()?;
    let path = wide(&daemon()?.to_string_lossy());
    let args = if enable {
        wide(&format!("--enable-service {sid}"))
    } else {
        wide("--disable-service")
    };
    let verb = wide("runas");
    unsafe {
        let mut launch = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as _,
            lpVerb: verb.as_ptr(),
            lpFile: path.as_ptr(),
            lpParameters: args.as_ptr(),
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            ..Default::default()
        };
        if ShellExecuteExW(&mut launch) == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut exit = 1;
        WaitForSingleObject(launch.hProcess, 30000);
        GetExitCodeProcess(launch.hProcess, &mut exit);
        CloseHandle(launch.hProcess);
        if exit != 0 {
            return Err(io::Error::other("无法切换后台模式"));
        }
    }
    Ok(())
}

fn request(service: bool, command: &Command) -> io::Result<Reply> {
    // The server may still be flushing the previous reply when Save is
    // immediately followed by Connect. Only retry pre-connection failures.
    for _ in 0..25 {
        match pipe::request(service, command) {
            Err(e) if e.raw_os_error() == Some(231) => thread::sleep(Duration::from_millis(20)),
            result => return result,
        }
    }
    Err(io::ErrorKind::TimedOut.into())
}

fn export(report: &str) -> io::Result<String> {
    let home = PathBuf::from(
        env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .ok_or(io::ErrorKind::NotFound)?,
    );
    let downloads = home.join("Downloads");
    let folder = if downloads.is_dir() { downloads } else { home };
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let path = folder.join(format!("RuijieConnect-诊断-{stamp}.txt"));
    let mut file = std::fs::File::create_new(&path)?;
    file.write_all(report.as_bytes())?;
    Ok(format!("报告已保存到 {}", path.display()))
}

fn run(rx: mpsc::Receiver<Command>) {
    #[cfg(windows)]
    let mut notices = tray::Notices::default();
    let mut next_launch = Instant::now();
    let mut previous = None;
    let mut save_failed = false;
    let mut first = true;
    let mut startup = true;
    loop {
        let mut cmd = if first {
            Command::Status
        } else {
            rx.recv_timeout(Duration::from_secs(1))
                .unwrap_or(Command::Status)
        };
        first = false;
        match cmd {
            Command::CheckUpdate => {
                check_release(true);
                continue;
            }
            Command::InstallUpdate => {
                install_release();
                continue;
            }
            Command::Quit => {
                emit(Event::Quit);
                return;
            }
            Command::SetService { enabled } => {
                if set_service(enabled).is_err() {
                    emit(Event::Message(
                        "切换失败，请确认管理员授权和安装位置。".into(),
                    ));
                } else {
                    if enabled {
                        let _ = request(false, &Command::DisconnectAndQuit);
                    }
                    emit(Event::Message(
                        "已切换后台模式。不同模式的账号配置独立保存。".into(),
                    ));
                }
                next_launch = Instant::now();
                continue;
            }
            Command::Connect | Command::Reconnect if save_failed => {
                save_failed = false;
                continue;
            }
            _ => {}
        }
        let service = !matches!(pipe::service_pid(), Ok(None));
        let mut reply = request(service, &cmd);
        if !service
            && reply.is_err()
            && next_launch <= Instant::now()
            && !matches!(cmd, Command::DisconnectAndQuit)
        {
            next_launch = Instant::now() + Duration::from_secs(10);
            if start_user().is_ok() {
                for _ in 0..30 {
                    thread::sleep(Duration::from_millis(100));
                    if request(false, &Command::Status).is_ok() {
                        reply = request(false, &cmd);
                        break;
                    }
                }
            }
        }
        if let Command::Save { password, .. } = &mut cmd {
            password.zeroize();
            save_failed = !matches!(&reply, Ok(r) if r.error.is_none());
        }
        match reply {
            Ok(reply) => {
                let state = reply.state;
                if startup {
                    startup = false;
                    if state.settings.update_check {
                        check_release(false);
                    }
                }
                if let Some(error) = reply.error {
                    emit(Event::Message(error));
                } else if matches!(cmd, Command::DisconnectAndQuit) {
                    emit(Event::Quit);
                    return;
                } else if let Some(report) = reply.report {
                    emit(Event::Message(
                        export(&report).unwrap_or_else(|_| "无法保存报告，请检查下载目录。".into()),
                    ));
                }
                #[cfg(windows)]
                let notice = notices.next(&state);
                #[cfg(windows)]
                if previous != Some(state.phase) || notice.is_some() {
                    previous = Some(state.phase);
                    tray::change(state.phase, notice);
                }
                #[cfg(target_os = "linux")]
                {
                    previous = Some(state.phase);
                }
                emit(Event::State(state));
            }
            Err(_) => {
                if previous != Some(Phase::DaemonError) {
                    previous = Some(Phase::DaemonError);
                    #[cfg(windows)]
                    tray::change(Phase::DaemonError, None);
                    emit(Event::State(Snapshot {
                        phase: Phase::DaemonError,
                        service_mode: service,
                        detail: "无法连接认证后台，请检查服务状态或修复安装。".into(),
                        ..Default::default()
                    }));
                }
                if !matches!(cmd, Command::Status) {
                    emit(Event::Message("后台暂不可用，操作没有完成。".into()));
                }
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn check_release(manual: bool) {
    if manual {
        emit(Event::NoUpdate);
    }
}
#[cfg(target_os = "linux")]
fn install_release() {
    emit(Event::Message("请通过 Linux 安装包更新".into()));
}
#[cfg(target_os = "linux")]
fn set_service(_: bool) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}
