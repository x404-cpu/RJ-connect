use std::fmt::Write;

use rj_ipc::Diagnostic;

use super::CHECKS;

/// Build the report from a fixed catalog and boolean outcomes only. Do not copy
/// free-form strings from IPC, event logs, network adapters or protocol replies.
pub fn export_report(results: &[Diagnostic]) -> String {
    let mut report = String::from("Ruijie Connect 校园网诊断报告（已脱敏）\r\n\r\n");
    for check in CHECKS {
        let status = results
            .iter()
            .rev()
            .find(|item| item.id == check.id)
            .map(|item| item.ok);
        let outcome = match status {
            Some(true) => "通过",
            Some(false) => "需检查",
            None => "未检测",
        };
        let _ = write!(report, "{}    {outcome}\r\n", check.title);
        if status == Some(false) {
            let hint = match check.id {
                "npcap" if cfg!(target_os="linux") => "检查 rj-daemon 是否具有 CAP_NET_RAW 权限。",
                "npcap" => "检查 Npcap 组件和驱动服务状态。",
                "link" => "检查网线、网口和物理网卡选择。",
                "auth" => "核对本程序的校园网认证状态和服务选项。",
                "ip" => "检查有线网卡的 DHCP、IPv4 地址和子网掩码。",
                "gateway" => "检查 IPv4 网关配置，部分网关会限制 ICMP 回显。",
                "internet" => "检查有线网卡到阿里公共 DNS 的 TCP 443 连接。",
                "dns" => "检查有线网卡的 DNS 配置、阿里 DoH 和代理分流。",
                "quic" => "检查到阿里公共 DNS 的 UDP 443、QUIC 握手和系统时间。",
                _ => continue,
            };
            let _ = write!(report, "    {hint}\r\n");
        }
    }
    report.push_str("\r\n外网、DNS 和 QUIC 检测仅反映指定目标的连通情况。校园网认证状态请查看 802.1X 一项。\r\n");
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_does_not_copy_untrusted_fields_or_unknown_check_ids() {
        let private = "私密信息 192.0.2.3 00-01-02-03-04-05\r\n";
        let mut entry = Diagnostic {
            id: "dns".into(),
            title: private.into(),
            detail: private.into(),
            ok: false,
        };
        let good = entry.clone();
        entry.id = private.into();
        let report = export_report(&[entry, good]);
        assert!(report.contains("DNS 解析    需检查"));
        assert!(report.contains("IPv4 配置    未检测"));
        assert!(!report.contains("私密信息"));
        assert!(!report.contains("192.0.2"));
        assert!(!report.contains("00-01-02"));
    }
}
