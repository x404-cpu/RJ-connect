use windows_sys::Win32::{
    Foundation::NO_ERROR,
    NetworkManagement::{
        IpHelper::{
            GetBestInterface, IF_TYPE_ETHERNET_CSMACD, IF_TYPE_PPP, IF_TYPE_PROP_VIRTUAL,
            IF_TYPE_TUNNEL, MIB_IF_ROW2,
        },
        Ndis::IfOperStatusUp,
    },
};

use super::{network, Context, Outcome};
use crate::adapter::{text, visit_interfaces};

fn is_tunnel(row: &MIB_IF_ROW2) -> bool {
    if matches!(
        row.Type,
        IF_TYPE_PPP | IF_TYPE_TUNNEL | IF_TYPE_PROP_VIRTUAL
    ) {
        return true;
    }
    let description = text(&row.Description).to_ascii_lowercase();
    [
        "wintun",
        "wireguard",
        "tap-windows",
        "vpn",
        "tailscale",
        "sing-box",
        "tun adapter",
    ]
    .iter()
    .any(|marker| description.contains(marker))
}

pub(super) fn probe(context: &Context<'_>) -> Outcome {
    let selected = context.wired()?.index;
    let mut preferred = 0;
    let dest = u32::from_ne_bytes(network::TARGET.ip().octets());
    // SAFETY: a valid output pointer and network-order IPv4. This is a route
    // lookup only: it sends no traffic over the potentially conflicting adapter.
    if unsafe { GetBestInterface(dest, &mut preferred) } != NO_ERROR {
        return Err("无法获取外网检测目标的 IPv4 路由");
    }

    let mut tunnel_active = false;
    let mut virtual_route = false;
    visit_interfaces(|_, row| {
        if row.OperStatus != IfOperStatusUp || row.InterfaceIndex == selected {
            return;
        }
        let tunnel = is_tunnel(row);
        tunnel_active |= tunnel;
        let virtual_ethernet = row.Type == IF_TYPE_ETHERNET_CSMACD
            && row.InterfaceAndOperStatusFlags._bitfield & 1 == 0;
        if row.InterfaceIndex == preferred {
            virtual_route = tunnel || virtual_ethernet;
        }
    });
    if virtual_route {
        Err("系统优先通过 VPN 或虚拟网卡访问检测目标，请检查代理分流")
    } else if preferred != selected {
        Err("检测目标的系统路由使用其他网卡，请检查无线连接或网络优先级")
    } else if tunnel_active {
        Ok("有活动的 VPN 或隧道，检测目标仍优先使用所选网卡")
    } else {
        Ok("检测目标的系统路由使用所选网卡")
    }
}
