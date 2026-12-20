#[cfg(target_os = "linux")]
use std::net::Ipv4Addr;
#[cfg(windows)]
use std::{ffi::OsString, net::Ipv4Addr, os::windows::ffi::OsStringExt, path::PathBuf, ptr};

mod dns;
#[cfg(windows)]
mod gateway;
mod network;
mod quic;
mod report;

pub use report::export_report;

use rj_ipc::{Adapter, Diagnostic};
#[cfg(windows)]
use windows_sys::{
    core::w,
    Win32::System::{
        Services::{
            CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceStatus,
            SC_MANAGER_CONNECT, SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_STATUS,
        },
        SystemInformation::GetSystemDirectoryW,
    },
};

// Keep results free of OS errors, addresses, raw data and account information.
type Outcome = Result<&'static str, &'static str>;

struct Context<'a> {
    adapter: Option<&'a Adapter>,
    online: bool,
}

impl Context<'_> {
    fn wired(&self) -> Result<&Adapter, &'static str> {
        match self.adapter {
            Some(nic) if nic.up => Ok(nic),
            Some(_) => Err("链路未连接，请检查网线和网口"),
            None => Err("未选中物理以太网卡，请检查设备或重新选择"),
        }
    }

    fn source(&self) -> Result<Ipv4Addr, &'static str> {
        let nic = self.wired()?;
        let ip = nic
            .ipv4
            .parse::<Ipv4Addr>()
            .map_err(|_| "有线网卡尚未分配 IPv4 地址")?;
        if ip.is_link_local() {
            Err("系统分配了链路本地地址，请检查 DHCP")
        } else if ip.is_unspecified()
            || ip.is_loopback()
            || ip.is_multicast()
            || ip.is_broadcast()
            || nic.index == 0
        {
            Err("有线网卡 IPv4 配置无效")
        } else {
            Ok(ip)
        }
    }
}

struct Check {
    id: &'static str,
    title: &'static str,
    run: fn(&Context<'_>) -> Outcome,
}

const CHECKS: &[Check] = &[
    Check {
        id: "npcap",
        title: if cfg!(windows) {
            "Npcap 驱动"
        } else {
            "原始套接字权限"
        },
        run: npcap,
    },
    Check {
        id: "link",
        title: "以太网连接",
        run: link,
    },
    Check {
        id: "auth",
        title: "802.1X 认证",
        run: auth,
    },
    Check {
        id: "ip",
        title: "IPv4 配置",
        run: ip,
    },
    Check {
        id: "gateway",
        title: "本地网关",
        run: gateway::probe,
    },
    Check {
        id: "internet",
        title: "互联网连接",
        run: network::internet,
    },
    Check {
        id: "dns",
        title: "DNS 解析",
        run: dns::probe,
    },
    Check {
        id: "quic",
        title: "UDP 与 QUIC",
        run: quic::probe,
    },
];

impl Check {
    fn inspect(&self, context: &Context<'_>) -> Diagnostic {
        let result = (self.run)(context);
        Diagnostic {
            id: self.id.into(),
            title: self.title.into(),
            ok: result.is_ok(),
            detail: result.unwrap_or_else(|message| message).into(),
        }
    }
}

/// No changes to authentication, routing or drivers. Unknown IDs run no probes.
pub fn diagnose(adapter: Option<&Adapter>, online: bool, id: Option<&str>) -> Vec<Diagnostic> {
    let context = Context { adapter, online };
    if let Some(id) = id {
        return CHECKS
            .iter()
            .find(|check| check.id == id)
            .map(|check| check.inspect(&context))
            .into_iter()
            .collect();
    }
    // Avoid adding together timeouts on an offline network. Preserve the UI's
    // catalog order regardless of the order in which probes complete.
    std::thread::scope(|scope| {
        let jobs: Vec<_> = CHECKS
            .iter()
            .map(|check| {
                let job =
                    std::thread::Builder::new().spawn_scoped(scope, || check.inspect(&context));
                (check, job)
            })
            .collect();
        jobs.into_iter()
            .map(|(check, job)| match job {
                Ok(handle) => handle.join().unwrap_or_else(|_| Diagnostic {
                    id: check.id.into(),
                    title: check.title.into(),
                    ok: false,
                    detail: "检测任务异常退出".into(),
                }),
                Err(_) => check.inspect(&context),
            })
            .collect()
    })
}

#[cfg(windows)]
fn npcap(_: &Context<'_>) -> Outcome {
    let mut system = [0u16; 260];
    // SAFETY: GetSystemDirectoryW takes the buffer length in UTF-16 code units.
    let len = unsafe { GetSystemDirectoryW(system.as_mut_ptr(), system.len() as u32) } as usize;
    if len == 0 || len >= system.len() {
        return Err("无法读取系统目录，请检查 Windows 状态");
    }
    let dir = PathBuf::from(OsString::from_wide(&system[..len])).join("Npcap");
    if !dir.join("wpcap.dll").is_file() || !dir.join("Packet.dll").is_file() {
        return Err("缺少 Npcap 组件，请运行安装程序修复");
    }

    // SAFETY: only query the local service. Close each successful handle before
    // returning. No packet capture, driver start, elevation or UI is involved.
    unsafe {
        let manager = OpenSCManagerW(ptr::null(), ptr::null(), SC_MANAGER_CONNECT);
        if manager.is_null() {
            return Err("无法打开 Windows 服务管理器");
        }
        let service = OpenServiceW(manager, w!("npcap"), SERVICE_QUERY_STATUS);
        CloseServiceHandle(manager);
        if service.is_null() {
            return Err("无法访问 Npcap 驱动服务，请检查安装状态与权限");
        }
        let mut status = SERVICE_STATUS::default();
        let queried = QueryServiceStatus(service, &mut status);
        CloseServiceHandle(service);
        if queried == 0 {
            return Err("无法查询 Npcap 驱动服务状态");
        }
        if status.dwCurrentState != SERVICE_RUNNING {
            return Err("Npcap 驱动服务未运行");
        }
    }
    Ok("组件齐全，驱动服务正在运行")
}

fn link(context: &Context<'_>) -> Outcome {
    context.wired()?;
    Ok("物理以太网链路已连接")
}

fn auth(context: &Context<'_>) -> Outcome {
    if context.online {
        Ok("已收到校园网认证成功响应")
    } else {
        Err("当前没有由本程序建立的认证会话")
    }
}

fn ip(context: &Context<'_>) -> Outcome {
    context.source()?;
    let nic = context.wired()?;
    let mask = nic.mask.parse::<Ipv4Addr>().map_err(|_| "缺少子网掩码")?;
    let host = !u32::from(mask);
    if mask.is_unspecified() || host & host.wrapping_add(1) != 0 {
        return Err("子网掩码无效，请检查有线网卡配置");
    }
    Ok("有线网卡已获得有效的 IPv4 地址和子网掩码")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authentication_is_independent_of_ip_and_external_probes() {
        let nic = Adapter {
            index: 3,
            up: true,
            ipv4: "169.254.5.3".into(),
            mask: "255.255.0.0".into(),
            ..Default::default()
        };
        assert!(diagnose(Some(&nic), true, Some("auth"))[0].ok);
        assert!(!diagnose(Some(&nic), true, Some("ip"))[0].ok);
        assert!(!diagnose(Some(&nic), false, Some("auth"))[0].ok);
        assert!(diagnose(Some(&nic), false, Some("link"))[0].ok);
    }

    /// Manual smoke test, no authentication packets or network configuration changes.
    #[test]
    #[ignore = "需要物理有线网卡，会连接本网关、首选 DNS 和阿里公共 DNS"]
    fn live_wired_probes() {
        let nic = crate::adapters()
            .into_iter()
            .find(|nic| nic.up)
            .expect("需要接入有线网卡");
        let results = diagnose(Some(&nic), false, None);
        assert_eq!(results.len(), CHECKS.len());
        for entry in results {
            if entry.id != "auth" {
                println!("{}  {}  {}", entry.title, entry.ok, entry.detail);
            }
        }
    }

    #[test]
    fn all_checks_keep_catalog_order_without_an_adapter() {
        let results = diagnose(None, false, None);
        assert_eq!(results.len(), CHECKS.len());
        for (item, check) in results.iter().zip(CHECKS) {
            assert_eq!(item.id, check.id);
            assert!(!item.detail.is_empty());
        }
    }

    #[test]
    fn unknown_ids_and_missing_links() {
        assert!(diagnose(None, false, Some("unknown")).is_empty());
        let result = diagnose(None, false, Some("link"));
        assert_eq!(result.len(), 1);
        assert!(!result[0].ok);
    }

    #[test]
    fn rejects_non_contiguous_netmask() {
        let mut nic = Adapter {
            index: 1,
            up: true,
            ipv4: "192.0.2.4".into(),
            mask: "255.255.0.255".into(),
            ..Default::default()
        };
        assert!(!diagnose(Some(&nic), true, Some("ip"))[0].ok);
        nic.mask = "255.255.255.0".into();
        assert!(diagnose(Some(&nic), true, Some("ip"))[0].ok);
    }
}

#[cfg(target_os = "linux")]
fn npcap(context: &Context<'_>) -> Outcome {
    rj_core::check(&context.adapter.ok_or("未选择网卡")?.name)
        .map(|_| "可收发 EAPOL 报文")
        .map_err(|_| "请检查网卡及后台 CAP_NET_RAW 权限")
}

#[cfg(target_os = "linux")]
mod gateway {
    use super::*;
    pub(super) fn probe(context: &Context<'_>) -> Outcome {
        let nic = context.wired()?;
        let gateway = nic
            .gateway
            .parse::<Ipv4Addr>()
            .map_err(|_| "没有 IPv4 网关")?;
        let result = std::process::Command::new("/usr/bin/ping")
            .args([
                "-n",
                "-c",
                "1",
                "-W",
                "2",
                "-I",
                &nic.name,
                &gateway.to_string(),
            ])
            .output()
            .map_err(|_| "无法运行 ping")?;
        if result.status.success() {
            Ok("网关可达")
        } else {
            Err("网关未响应 ICMP")
        }
    }
}
