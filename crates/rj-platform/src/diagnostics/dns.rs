use std::{
    net::{Ipv4Addr, UdpSocket},
    time::Duration,
};

use dns_parser::{Builder, Class, Opcode, Packet, QueryClass, QueryType, RData, ResponseCode};
use socket2::Type;

use super::{network, Context, Outcome};

pub(super) const NAME: &str = "dns.alidns.com";

fn query(id: u16) -> Result<Vec<u8>, &'static str> {
    let mut request = Builder::new_query(id, true);
    request.add_question(NAME, false, QueryType::A, QueryClass::IN);
    request.build().map_err(|_| "无法构建 DNS 查询")
}

fn validate(id: u16, bytes: &[u8]) -> Outcome {
    let packet = Packet::parse(bytes).map_err(|_| "收到无效的 DNS 数据")?;
    let header = packet.header;
    if header.id != id
        || header.query
        || header.opcode != Opcode::StandardQuery
        || packet.questions.len() != 1
        || packet.questions[0].qclass != QueryClass::IN
        || packet.questions[0].qtype != QueryType::A
        || !packet.questions[0]
            .qname
            .to_string()
            .eq_ignore_ascii_case(NAME)
    {
        return Err("DNS 应答与请求不匹配");
    }
    if header.truncated
        || header.response_code != ResponseCode::NoError
        || !packet
            .answers
            .iter()
            .any(|r| r.cls == Class::IN && matches!(r.data, RData::A(_)))
    {
        return Err("有线网卡的 DNS 服务器未返回有效 IPv4 记录");
    }
    Ok("有线网卡的首选 DNS 服务器已返回 IPv4 记录")
}

pub(super) fn probe(context: &Context<'_>) -> Outcome {
    let server = context
        .wired()?
        .dns
        .parse::<Ipv4Addr>()
        .map_err(|_| "有线网卡没有 IPv4 DNS 服务器")?;
    #[cfg(windows)]
    if server == Ipv4Addr::new(223,5,5,5) {
        use std::os::windows::process::CommandExt;
        let addr = context.wired()?.ipv4.parse::<Ipv4Addr>().map_err(|_| "未取得有线 IPv4 地址")?;
        if addr.is_link_local() || addr.is_unspecified() { return Err("有线 IPv4 地址不可用"); }
        let root = std::env::var_os("SystemRoot").ok_or("未找到系统目录")?;
        // RFC 8484 GET for dns.alidns.com A, transaction ID zero. Pin the
        // bootstrap address while retaining hostname and TLS verification.
        let response = std::process::Command::new(std::path::PathBuf::from(root).join(r"System32\curl.exe"))
            .args(["-q", "-fsS", "--noproxy", "*", "--interface", &addr.to_string(),
                "--resolve", "dns.alidns.com:443:223.5.5.5", "--max-time", "5",
                "--max-filesize", "65535", "-H", "accept: application/dns-message",
                "https://dns.alidns.com/dns-query?dns=AAABAAABAAAAAAAAA2RucwZhbGlkbnMDY29tAAABAAE"])
            .creation_flags(0x08000000).output().map_err(|_| "无法启动系统 DoH 检测")?;
        if !response.status.success() { return Err("阿里 DoH 请求失败，请检查有线路由和 TLS"); }
        validate(0, &response.stdout)?;
        return Ok("阿里 DoH 已通过有线网络返回 IPv4 记录");
    }
    if server.is_loopback()
        || server.is_unspecified()
        || server.is_multicast()
        || server.is_broadcast()
    {
        return Err("首选 DNS 地址无法通过物理网卡直接检测");
    }
    let id = getrandom::u32().map_err(|_| "无法生成 DNS 查询编号")? as u16;
    let request = query(id)?;
    let socket: UdpSocket = network::bound(context, Type::DGRAM)?.into();
    // Connected UDP accepts responses only from this address/port. Do not fall
    // back to the process-wide resolver: it may route via a VPN or Wi-Fi.
    socket
        .set_read_timeout(Some(Duration::from_millis(1800)))
        .and_then(|_| socket.connect((server, 53)))
        .and_then(|_| socket.send(&request))
        .map_err(|_| "无法通过有线网卡发送 DNS 查询，请检查代理分流")?;
    let mut buf = [0u8; 1500];
    let size = socket
        .recv(&mut buf)
        .map_err(|_| "首选 DNS 未响应 UDP 53 查询，请检查 DNS 或代理设置")?;
    validate(id, &buf[..size])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn require_matching_complete_answer_with_ipv4() {
        let mut bytes = query(101).unwrap();
        assert!(validate(101, &bytes).is_err());
        bytes[2] = 0x81;
        bytes[3] = 0x80;
        assert!(validate(101, &bytes).is_err());
        bytes[7] = 1;
        bytes.extend_from_slice(&[0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 192, 0, 2, 1]);
        assert!(validate(102, &bytes).is_err());
        assert!(validate(101, &bytes).is_ok());
        bytes[2] |= 2;
        assert!(validate(101, &bytes).is_err());
        assert!(validate(101, &[0; 5]).is_err());
    }
}
