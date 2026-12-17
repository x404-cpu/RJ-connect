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
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            account: String::new(),
            service: 0,
            adapter: String::new(),
            autoconnect: true,
            reconnect: true,
            remember: true,
            theme: "system".into(),
            debug: false,
            update_check: true,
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

pub mod pipe;
