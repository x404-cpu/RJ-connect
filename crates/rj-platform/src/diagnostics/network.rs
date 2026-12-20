use std::{
    net::{Ipv4Addr, SocketAddrV4},
    time::Duration,
};

use socket2::{Domain, Socket, Type};
#[cfg(windows)]
use std::os::windows::io::AsRawSocket;
#[cfg(windows)]
use windows_sys::Win32::Networking::WinSock::{
    setsockopt, IPPROTO_IP, IP_UNICAST_IF, SOCKET_ERROR,
};

use super::{Context, Outcome};

pub(super) const TARGET: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(223, 5, 5, 5), 443);

/// Set both the source address and IP_UNICAST_IF. Fail closed instead of retrying
/// through the system's preferred interface (potentially Wi-Fi or a tunnel).
pub(super) fn bound(context: &Context<'_>, kind: Type) -> Result<Socket, &'static str> {
    let source = context.source()?;
    let socket = Socket::new(Domain::IPV4, kind, None).map_err(|_| "无法创建检测套接字")?;
    #[cfg(target_os = "linux")]
    socket
        .bind_device(Some(context.wired()?.name.as_bytes()))
        .map_err(|_| "无法绑定有线网卡")?;
    #[cfg(windows)]
    {
        let index = context.wired()?.index.to_be_bytes();
        // SAFETY: Winsock expects the interface index as a DWORD in network byte order.
        let result = unsafe {
            setsockopt(
                socket.as_raw_socket() as _,
                IPPROTO_IP,
                IP_UNICAST_IF,
                index.as_ptr(),
                index.len() as i32,
            )
        };
        if result == SOCKET_ERROR {
            return Err("无法指定所选网卡，请重新检查以太网连接");
        }
    }
    socket
        .bind(&SocketAddrV4::new(source, 0).into())
        .map_err(|_| "无法绑定有线地址，请刷新网卡信息")?;
    Ok(socket)
}

pub(super) fn internet(context: &Context<'_>) -> Outcome {
    let socket = bound(context, Type::STREAM)?;
    socket
        .connect_timeout(&TARGET.into(), Duration::from_millis(1800))
        .map_err(|_| "有线网卡无法连接阿里公共 DNS 的 TCP 443 端口")?;
    Ok("已通过有线网卡建立外网 TCP 443 连接")
}
