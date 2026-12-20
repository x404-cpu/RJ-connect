//! Local protocol shared by the tray client and the authentication service.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    pub settings: Settings,
    pub phase: Phase,
    pub detail: String,
    pub daemon: bool,
    pub service_mode: bool,
    pub adapters: Vec<Adapter>,
    pub current: Option<Adapter>,
    pub online_secs: u64,
    pub last_auth: String,
    pub heartbeat: String,
    pub retries: u32,
    pub logs: Vec<String>,
    pub diagnostics: Vec<Diagnostic>,
    pub diagnosing: bool,
    pub needs_adapter: bool,
    pub has_password: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Settings {
    pub account: String,
    pub service: u8,
    pub adapter: String,
    pub autoconnect: bool,
    pub reconnect: bool,
    pub remember: bool,
    pub theme: String,
    pub debug: bool,
    pub update_check: bool,
    pub wired: [String; 3],
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            account: String::new(),
            service: 0,
            adapter: String::new(),
            autoconnect: cfg!(windows),
            reconnect: true,
            remember: cfg!(windows),
            theme: "system".into(),
            debug: false,
            update_check: true,
            wired: Default::default(),
        }
    }
}

#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Adapter {
    pub guid: String,
    pub name: String,
    pub description: String,
    pub up: bool,
    pub ipv4: String,
    pub mask: String,
    pub gateway: String,
    pub dns: String,
    pub mac: String,
    pub index: u32,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Diagnostic {
    pub id: String,
    pub title: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Unplugged,
    #[default]
    Idle,
    Authenticating,
    Authenticated,
    Online,
    InternetError,
    DnsError,
    Rejected,
    Retrying,
    DaemonError,
}

impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unplugged => "网线未连接",
            Self::Idle => "未连接",
            Self::Authenticating => "认证中",
            Self::Authenticated => "认证成功",
            Self::Online => "已连接",
            Self::InternetError => "外网异常",
            Self::DnsError => "DNS 异常",
            Self::Rejected => "认证失败",
            Self::Retrying => "正在重连",
            Self::DaemonError => "后台异常",
        }
    }
    pub fn is_online(self) -> bool {
        matches!(
            self,
            Self::Online | Self::Authenticated | Self::InternetError | Self::DnsError
        )
    }
}

// Commands may carry credentials. Deliberately do not implement Debug.
#[derive(Serialize, Deserialize)]
pub enum Command {
    Status,
    Save {
        settings: Settings,
        password: Option<String>,
    },
    Connect,
    Disconnect,
    Reconnect,
    Diagnose {
        id: Option<String>,
    },
    Export,
    CheckUpdate,
    InstallUpdate,
    SetService {
        enabled: bool,
    },
    Quit,
    DisconnectAndQuit,
}

#[derive(Serialize, Deserialize)]
pub struct Reply {
    pub state: Snapshot,
    pub error: Option<String>,
    pub report: Option<String>,
}

#[cfg_attr(target_os="linux",path="unix.rs")]
pub mod pipe;

impl Settings {
    pub fn static_prefix(&self) -> Result<Option<u32>, &'static str> {
        use std::net::Ipv4Addr;
        let [ip, mask, gateway] = &self.wired;
        if self.wired.iter().all(String::is_empty) { return Ok(None); }
        let parse = |s: &str| s.parse::<Ipv4Addr>().map(u32::from).map_err(|_| "请输入完整的 IPv4 地址、掩码和网关");
        let (a,m,g) = (parse(ip)?,parse(mask)?,parse(gateway)?);
        let bits = m.leading_ones();
        if !(1..=30).contains(&bits) || m != u32::MAX << (32-bits) {
            return Err("请填写连续的子网掩码");
        }
        for n in [a,g] {
            if matches!(n >> 24, 0 | 127 | 224..=255) || n >> 16 == 0xa9fe || n & !m == 0 || n & !m == !m {
                return Err("IP 和网关必须是有效的单播主机地址");
            }
        }
        if a == g || a & m != g & m { return Err("网关须与 IP 同网段且地址不同"); }
        Ok(Some(bits))
    }
}

#[test]
fn wired_validation() {
    let mut s = Settings::default();
    assert_eq!(s.static_prefix(), Ok(None));
    s.wired = ["192.0.2.8","255.255.255.0","192.0.2.1"].map(String::from);
    assert_eq!(s.static_prefix(), Ok(Some(24)));
    for bad in ["192.0.2.0","192.0.2.255","192.0.2.1","192.0.3.1","bad"] {
        s.wired[0] = bad.into();
        assert!(s.static_prefix().is_err());
    }
    s.wired = ["192.0.2.8","255.0.255.0","192.0.2.1"].map(String::from);
    assert!(s.static_prefix().is_err());
}
