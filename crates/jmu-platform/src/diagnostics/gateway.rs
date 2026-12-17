use std::{mem::size_of_val, net::Ipv4Addr, ptr};

use windows_sys::Win32::{
    Foundation::INVALID_HANDLE_VALUE,
    NetworkManagement::IpHelper::{
        IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho2Ex, ICMP_ECHO_REPLY, IP_SUCCESS,
    },
};

use super::{Context, Outcome};

pub(super) fn probe(context: &Context<'_>) -> Outcome {
    let src = context.source()?;
    let gateway = context
        .wired()?
        .gateway
        .parse::<Ipv4Addr>()
        .map_err(|_| "有线网卡未配置 IPv4 网关")?;
    if gateway.is_unspecified()
        || gateway.is_loopback()
        || gateway.is_multicast()
        || gateway.is_broadcast()
    {
        return Err("网关地址无效，请检查 IPv4 配置");
    }

    // Force the Ethernet source address even if Wi-Fi or a tunnel has the best route.
    let destination = u32::from_ne_bytes(gateway.octets());
    let data = b"Ruijie Connect";
    // An aligned ICMP_ECHO_REPLY plus room for the returned data and ICMP errors.
    let mut reply = [0u64; 32];
    // SAFETY: with no event or APC, IcmpSendEcho2Ex completes synchronously. Both
    // buffers remain live until the function returns and the ICMP handle is closed.
    let count = unsafe {
        let handle = IcmpCreateFile();
        if handle == INVALID_HANDLE_VALUE {
            return Err("无法打开系统 ICMP 接口");
        }
        let received = IcmpSendEcho2Ex(
            handle,
            ptr::null_mut(),
            None,
            ptr::null(),
            u32::from_ne_bytes(src.octets()),
            destination,
            data.as_ptr().cast(),
            data.len() as u16,
            ptr::null(),
            reply.as_mut_ptr().cast(),
            size_of_val(&reply) as u32,
            1200,
        );
        IcmpCloseHandle(handle);
        received
    };
    if count != 0 {
        // SAFETY: at least one reply is present. Only the leading fields shared
        // by ICMP_ECHO_REPLY and ICMP_ECHO_REPLY32 are needed on Windows x64.
        let first = unsafe { &*reply.as_ptr().cast::<ICMP_ECHO_REPLY>() };
        if first.Status == IP_SUCCESS && first.Address == destination {
            return Ok("本网关已响应 ICMP 回显");
        }
    }
    Err("网关未响应，可能禁用了 ICMP，请结合外网检测判断")
}
