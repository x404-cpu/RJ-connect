use crate::{
    policy::{select, Policy},
    session::{error_info, Session, Signal},
    storage::{self, Profile},
};
use rj_core::{Error, Event};
use rj_ipc::{pipe, Command, Diagnostic, Phase, Reply, Snapshot};
use rj_platform as platform;
use std::{
    io,
    path::PathBuf,
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

#[cfg(target_os="linux")]
fn time()->String{rj_platform::clock()}
#[cfg(windows)]
fn time() -> String {
    let mut t = Default::default();
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond)
}

struct Daemon {
    dir: PathBuf,
    profile: Profile,
    state: Snapshot,
    policy: Policy,
    session: Option<Session>,
    since: Option<Instant>,
    scan: Instant,
    diagnostics: Option<Receiver<Vec<Diagnostic>>>,
    health: Option<Receiver<(bool, bool)>>,
    network: Option<std::process::Child>,
    next_check: Instant,
}

#[cfg(target_os="linux")]
fn configure(guid: &str, settings: &rj_ipc::Settings, prefix: u32) -> io::Result<std::process::Child> {
    use std::process::{Command, Stdio};
    Command::new("/usr/bin/bash")
        .args(["--noprofile", "--norc", "-c", include_str!("wired.sh")])
        .env_remove("BASH_ENV")
        .env("RJ_GUID", guid)
        .env("RJ_ADDR", &settings.wired[0])
        .env("RJ_PREFIX", prefix.to_string())
        .env("RJ_GW", &settings.wired[2])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
}
#[cfg(windows)]
fn configure(guid: &str, settings: &rj_ipc::Settings, prefix: u32) -> io::Result<std::process::Child> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    let root = std::env::var_os("SystemRoot").ok_or(io::ErrorKind::NotFound)?;
    Command::new(PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"))
        .args(["-NoProfile", "-NonInteractive", "-Command", include_str!("wired.ps1")])
        .env("RJ_GUID", guid)
        .env("RJ_ADDR", &settings.wired[0])
        .env("RJ_PREFIX", prefix.to_string())
        .env("RJ_GW", &settings.wired[2])
        .creation_flags(0x08000000)
        .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
}

impl Daemon {
    fn apply_network(&mut self) {
        self.release_network();
        self.health = None;
        self.state.diagnostics.clear();
        self.diagnostics = None;
        self.state.diagnosing = false;
        self.next_check = Instant::now() + Duration::from_secs(10);
        let settings = &self.profile.settings;
        if let (Some(nic), Ok(Some(prefix))) = (&self.state.current, settings.static_prefix()) {
            self.network = configure(&nic.guid, settings, prefix).ok();
            if self.network.is_none() {
                self.log("无法启动静态网络配置");
            }
        }
    }
    fn release_network(&mut self) {
        if let Some(mut process) = self.network.take() {
            // EOF also triggers cleanup if the service process dies.
            drop(process.stdin.take());
            thread::spawn(move || { let _ = process.wait(); });
        }
    }
    fn log(&mut self, msg: &str) {
        let path = self.dir.join("logs");
        platform::append_log(&path, msg);
        self.state.logs = platform::read_logs(&path);
    }
    fn phase(&mut self, p: Phase, msg: &str) {
        if self.state.phase != p {
            self.log(p.label());
        }
        self.state.phase = p;
        self.state.detail = msg.into();
        if !p.is_online() {
            self.release_network();
            self.since = None;
            self.health = None;
            self.state.online_secs = 0;
        }
    }
    fn scan(&mut self) {
        self.state.adapters = platform::adapters();
        let next = select(
            &self.profile.settings,
            &self.state.adapters,
            self.state.current.as_ref(),
        );
        let changed = self.state.current.as_ref().map(|a| (&a.guid, a.up))
            != next.as_ref().map(|a| (&a.guid, a.up));
        self.state.current = next;
        self.scan = Instant::now() + Duration::from_secs(2);
        if !self.state.current.as_ref().is_some_and(|a| a.up) {
            if self.state.phase != Phase::Unplugged {
                self.session = None;
                self.policy.unplugged(self.profile.settings.reconnect);
                self.state.needs_adapter = true;
                self.phase(
                    Phase::Unplugged,
                    "未检测到可用的有线连接，请检查网线或选择网卡。",
                );
            }
        } else if changed || self.state.phase == Phase::Unplugged {
            self.session = None;
            self.state.needs_adapter = false;
            self.phase(Phase::Idle, "以太网已就绪");
            self.policy.restored();
        }
    }
    fn start(&mut self) {
        self.policy.due = None;
        let Some(a) = self.state.current.as_ref().filter(|a| a.up) else {
            self.state.needs_adapter = true;
            return;
        };
        match Session::start(&self.profile, a.guid.clone()) {
            Ok(s) => {
                self.session = Some(s);
                self.state.heartbeat.clear();
                self.phase(Phase::Authenticating, "正在等待校园网响应");
            }
            Err(msg) => {
                self.policy.stop();
                self.phase(Phase::Idle, msg);
            }
        }
    }
    fn handle(&mut self, event: Signal) {
        match event {
            Signal::Auth(e) => {
                let msg = match e {
                    Event::Started => "已发起认证",
                    Event::Identity => "已回复身份请求",
                    Event::Challenge => "已回复认证挑战",
                    Event::Online => {
                        self.state.last_auth = time();
                        self.state.heartbeat = time();
                        self.since = Some(Instant::now());
                        self.policy.attempts = 0;
                        self.state.needs_adapter = false;
                        self.next_check = Instant::now() + Duration::from_secs(2);
                        if (cfg!(target_os = "linux") || self.state.service_mode) && self.network.is_none() {
                            self.apply_network();
                        }
                        self.phase(Phase::Authenticated, "学校认证已通过");
                        "学校认证已通过"
                    }
                    Event::Heartbeat => {
                        self.state.heartbeat = time();
                        "已发送心跳"
                    }
                };
                if !self.state.phase.is_online() {
                    self.state.detail = msg.into();
                }
                if self.profile.settings.debug {
                    self.log(&format!("DEBUG  {msg}"));
                }
            }
            Signal::End(result) => {
                self.session = None;
                let err = result.err().unwrap_or(Error::Disconnected);
                let (msg, retry) = error_info(err);
                self.state.needs_adapter = matches!(err, Error::Timeout | Error::Adapter);
                if let Some(seconds) = self.policy.failure(retry, self.profile.settings.reconnect) {
                    self.phase(Phase::Retrying, &format!("{msg} {seconds} 秒后重试"));
                } else {
                    self.phase(if retry { Phase::Idle } else { Phase::Rejected }, msg);
                }
                self.scan = Instant::now();
            }
        }
    }
    fn tick(&mut self) {
        if let Some(status) = self.network.as_mut().and_then(|p| p.try_wait().ok().flatten()) {
            self.network = None;
            let reason = if cfg!(target_os = "linux") && status.code() == Some(23) {
                "NetworkManager 实际地址、网关或 DNS 不匹配，已请求回滚"
            } else if cfg!(target_os = "linux") {
                "静态配置未生效，请检查 NetworkManager 权限、原连接的 DHCP 设置及地址冲突"
            } else {
                match status.code() {
                    Some(2) => "上次网络配置尚未释放，请稍后重新保存",
                    Some(10) => "有线网卡不可用，请检查选择的网卡和网线",
                    Some(11) => "检测到已有手动地址或网关，未覆盖。请先将以太网改为自动获取",
                    Some(12) => "无法启用阿里 DoH，请检查 Windows 加密 DNS 策略",
                    Some(13) => "Windows 无法添加静态 IPv4 地址",
                    Some(14) => "IPv4 地址冲突或尚未就绪，请核对网口分配的地址",
                    Some(15) => "Windows 无法添加默认网关",
                    Some(16) => "Windows 无法设置有线 DNS",
                    Some(17) => "应用后核对 IP、网关或 DNS 失败",
                    _ => "静态配置进程异常退出，请重新保存网络配置",
                }
            };
            self.log(reason);
            self.state.detail = reason.into();
        }
        if Instant::now() >= self.scan {
            self.scan();
        }
        while let Some(e) = self.session.as_ref().and_then(|s| s.events.try_recv().ok()) {
            self.handle(e);
        }
        if self.policy.due.is_some_and(|at| Instant::now() >= at) {
            self.start();
        }
        self.state.retries = self.policy.attempts;
        if let Some(start) = self.since {
            self.state.online_secs = start.elapsed().as_secs();
            if self.health.is_none() && Instant::now() >= self.next_check {
                let nic = self.state.current.clone();
                let (tx, rx) = mpsc::channel();
                self.health = Some(rx);
                thread::spawn(move || {
                    let ok = |id| {
                        platform::diagnose(nic.as_ref(), true, Some(id))
                            .iter()
                            .any(|r| r.ok)
                    };
                    let internet = ok("internet");
                    let mut dns = ok("dns");
                    // One dropped UDP response should not mark a working
                    // connection as broken for the next minute.
                    #[cfg(target_os = "linux")]
                    if internet && !dns {
                        thread::sleep(Duration::from_millis(400));
                        dns = ok("dns");
                    }
                    let _ = tx.send((internet, dns));
                });
            }
            if let Some((net, dns)) = self.health.as_ref().and_then(|r| r.try_recv().ok()) {
                self.health = None;
                self.next_check = Instant::now() + Duration::from_secs(60);
                if (cfg!(target_os = "linux") || self.state.service_mode) && !self.profile.settings.wired[0].is_empty()
                    && self.network.is_none() {
                    let reason = self.state.detail.clone();
                    self.phase(Phase::InternetError, &reason);
                } else if !net {
                    self.phase(Phase::InternetError, "校园网已认证，外网探测未通过");
                } else if !dns {
                    self.phase(Phase::DnsError, "校园网已认证，DNS 解析异常");
                } else {
                    self.phase(Phase::Online, "校园网连接正常");
                }
            }
        }
        if let Some(results) = self.diagnostics.as_ref().and_then(|r| r.try_recv().ok()) {
            self.diagnostics = None;
            self.state.diagnosing = false;
            for r in results {
                if let Some(old) = self.state.diagnostics.iter_mut().find(|o| o.id == r.id) {
                    *old = r;
                } else {
                    self.state.diagnostics.push(r);
                }
            }
            if self.profile.settings.debug {
                self.log("DEBUG  诊断完成");
            }
        }
    }
    fn apply(&mut self, cmd: Command) -> Result<(), &'static str> {
        match cmd {
            Command::Save {
                mut settings,
                password,
            } => {
                let password = Zeroizing::new(password);
                settings.static_prefix()?;
                if settings.service > 3
                    || settings.account.len() > 192
                    || settings.adapter.len() > 64
                    || !matches!(settings.theme.as_str(), "system" | "dark" | "light")
                    || password.as_ref().is_some_and(|s| s.len() > 192)
                {
                    return Err("请检查账号、密码、服务或网卡设置");
                }
                if !settings.remember {
                    settings.autoconnect = false;
                }
                let same = settings.account == self.profile.settings.account;
                let pass = password.as_ref().cloned().unwrap_or_else(|| {
                    if same {
                        self.profile.password.clone()
                    } else {
                        String::new()
                    }
                });
                let refresh = (cfg!(target_os = "linux") || self.state.service_mode) && self.state.phase.is_online()
                    && (settings.wired != self.profile.settings.wired ||
                        (self.network.is_none() && !settings.wired[0].is_empty()));
                let changed = settings.adapter != self.profile.settings.adapter;
                let p = Profile {
                    settings,
                    password: pass,
                };
                p.save(&self.dir).map_err(|_| {
                    if cfg!(target_os="linux") && p.settings.remember {
                        "无法保存配置，请解锁系统密钥环或取消勾选记住密码"
                    } else { "无法加密或保存配置" }
                })?;
                self.profile = p;
                if changed {
                    self.state.needs_adapter = false;
                    self.scan();
                }
                if refresh && self.state.phase.is_online() {
                    self.phase(Phase::Authenticated, "正在应用有线网络配置");
                    self.apply_network();
                }
                if !self.profile.settings.reconnect
                    && self.policy.attempts > 0
                    && self.session.is_none()
                {
                    self.policy.stop();
                    self.phase(Phase::Idle, "已停止重试");
                }
            }
            Command::Connect | Command::Reconnect => {
                if self.profile.password.is_empty() || self.profile.settings.account.is_empty() {
                    return Err("请先填写账号和密码");
                }
                if matches!(cmd, Command::Connect) && self.session.is_some() {
                    return Ok(());
                }
                self.session = None;
                self.scan();
                self.policy.start();
                self.start();
            }
            Command::Disconnect | Command::DisconnectAndQuit => {
                self.policy.stop();
                self.session = None;
                self.phase(Phase::Idle, "已手动断开");
            }
            Command::Diagnose { id } if !self.state.diagnosing => {
                let (tx, rx) = mpsc::channel();
                self.state.diagnosing = true;
                self.diagnostics = Some(rx);
                let nic = self.state.current.clone();
                let online = self.state.phase.is_online();
                thread::spawn(move || {
                    let _ = tx.send(platform::diagnose(nic.as_ref(), online, id.as_deref()));
                });
            }
            _ => {}
        }
        Ok(())
    }
}

pub fn run(service: bool, owner: String, stop: Receiver<()>) -> io::Result<()> {
    let server = pipe::Server::bind(service, &owner)?;
    let mut dir = storage::root(service)?;
    if service {
        dir.push(&owner);
        std::fs::create_dir_all(&dir)?;
    }
    let saved = Profile::load(&dir);
    let bad = saved.is_err();
    let profile = saved.unwrap_or_default();
    let now = Instant::now();
    let mut d = Daemon {
        state: Snapshot {
            daemon: true,
            service_mode: service,
            logs: platform::read_logs(&dir.join("logs")),
            ..Default::default()
        },
        dir,
        profile,
        policy: Policy::default(),
        session: None,
        since: None,
        scan: now,
        network: None,
        next_check: now,
        diagnostics: None,
        health: None,
    };
    if d.profile.settings.autoconnect && !d.profile.password.is_empty() {
        d.policy.start();
    }
    d.scan();
    if bad {
        d.state.detail = "无法解密已有配置，请重新填写账号和密码。".into();
    }
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        server.serve(|cmd| {
            let (reply, resp) = mpsc::channel();
            tx.send((cmd, reply)).ok()?;
            resp.recv().ok()
        })
    });
    while stop.try_recv().is_err() {
        d.tick();
        if let Ok((cmd, reply)) = rx.recv_timeout(Duration::from_millis(150)) {
            let quit = !service && matches!(cmd, Command::DisconnectAndQuit);
            let report = matches!(cmd, Command::Export)
                .then(|| platform::export_report(&d.state.diagnostics));
            let error = d.apply(cmd).err().map(String::from);
            d.state.settings = d.profile.settings.clone();
            d.state.has_password = !d.profile.password.is_empty();
            let _ = reply.send(Reply {
                state: d.state.clone(),
                error,
                report,
            });
            if quit {
                thread::sleep(Duration::from_millis(150));
                break;
            }
        }
    }
    if let Some(mut child) = d.network.take() { drop(child.stdin.take()); let _ = child.wait(); }
    Ok(())
}
