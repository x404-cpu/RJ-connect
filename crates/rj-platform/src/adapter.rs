use std::{ffi::CStr, mem::size_of, net::Ipv4Addr, ptr};

use rj_ipc::Adapter;
use windows_sys::Win32::{
    Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR},
    NetworkManagement::{
        IpHelper::{
            GetAdaptersAddresses, GetIfEntry2, GAA_FLAG_INCLUDE_ALL_INTERFACES,
            GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_MULTICAST,
            IF_TYPE_ETHERNET_CSMACD, IP_ADAPTER_ADDRESSES_LH, MIB_IF_ROW2,
        },
        Ndis::IfOperStatusUp,
    },
    Networking::WinSock::{IpDadStatePreferred, AF_INET, SOCKADDR_IN, SOCKET_ADDRESS},
};

/// Includes unplugged physical adapters so a saved selection can survive a cable change.
/// The GUID, unlike ifIndex or the localized alias, identifies the saved adapter.
pub fn adapters() -> Vec<Adapter> {
    let mut wired = Vec::new();
    visit_interfaces(|address, row| {
        if is_wired(row) {
            // SAFETY: visit_interfaces keeps the OS-owned linked lists in its buffer alive.
            wired.push(unsafe { to_adapter(address, row) });
        }
    });
    // Keep Windows' metric ordering for interfaces with the same status.
    wired.sort_by_key(|nic| (!nic.up, nic.ipv4.is_empty()));
    wired
}

// GetAdaptersAddresses returns self-referential linked lists. Keep the aligned buffer
// in one place and expose borrowed records to the callback only during traversal.
pub(super) fn visit_interfaces(mut visit: impl FnMut(&IP_ADAPTER_ADDRESSES_LH, &MIB_IF_ROW2)) {
    let flags = GAA_FLAG_INCLUDE_GATEWAYS
        | GAA_FLAG_INCLUDE_ALL_INTERFACES
        | GAA_FLAG_SKIP_ANYCAST
        | GAA_FLAG_SKIP_MULTICAST;
    let mut bytes = 15 * 1024u32;
    // The adapter list can change between calls, especially while a VPN comes up.
    for _ in 0..3 {
        let mut buf = vec![0u64; (bytes as usize).div_ceil(size_of::<u64>())];
        let mut current = buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: buf has at least bytes bytes and 8-byte alignment on Windows x64.
        match unsafe {
            GetAdaptersAddresses(AF_INET.into(), flags, ptr::null(), current, &mut bytes)
        } {
            ERROR_BUFFER_OVERFLOW => continue,
            NO_ERROR => (),
            _ => return,
        }
        // SAFETY: on success the API provides a null-terminated list within buf.
        while let Some(address) = unsafe { current.as_ref() } {
            let mut row = MIB_IF_ROW2 {
                InterfaceLuid: address.Luid,
                ..Default::default()
            };
            // SAFETY: GetIfEntry2 reads InterfaceLuid and initializes the row on success.
            if unsafe { GetIfEntry2(&mut row) } == NO_ERROR {
                visit(address, &row);
            }
            current = address.Next;
        }
        break;
    }
}

fn is_wired(row: &MIB_IF_ROW2) -> bool {
    // First two SDK bitfields in MIB_IF_ROW2.InterfaceAndOperStatusFlags.
    const HARDWARE: u8 = 1;
    const FILTER: u8 = 2;
    row.Type == IF_TYPE_ETHERNET_CSMACD
        && row.PhysicalAddressLength == 6
        && row.InterfaceAndOperStatusFlags._bitfield & (HARDWARE | FILTER) == HARDWARE
}

pub(super) fn text(value: &[u16]) -> String {
    let len = value.iter().position(|&c| c == 0).unwrap_or(value.len());
    String::from_utf16_lossy(&value[..len])
}

// SAFETY: value must point into a live GetAdaptersAddresses buffer.
unsafe fn ipv4(value: SOCKET_ADDRESS) -> Option<Ipv4Addr> {
    if value.lpSockaddr.is_null()
        || value.iSockaddrLength < size_of::<SOCKADDR_IN>() as i32
        || unsafe { (*value.lpSockaddr).sa_family } != AF_INET
    {
        return None;
    }
    let ip = unsafe {
        (*value.lpSockaddr.cast::<SOCKADDR_IN>())
            .sin_addr
            .S_un
            .S_addr
    };
    Some(Ipv4Addr::from(ip.to_ne_bytes()))
}

// SAFETY: all address pointers must belong to a live GetAdaptersAddresses buffer.
unsafe fn to_adapter(a: &IP_ADAPTER_ADDRESSES_LH, row: &MIB_IF_ROW2) -> Adapter {
    let mut nic = Adapter {
        guid: if a.AdapterName.is_null() {
            String::new()
        } else {
            unsafe { CStr::from_ptr(a.AdapterName.cast()) }
                .to_string_lossy()
                .into_owned()
        },
        index: row.InterfaceIndex,
        name: text(&row.Alias),
        description: text(&row.Description),
        mac: row.PhysicalAddress[..6]
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join("-"),
        up: row.OperStatus == IfOperStatusUp,
        ..Default::default()
    };

    // Match the authentication engine's first preferred IPv4, gateway and DNS.
    // 802.1X can start before DHCP has assigned an address.
    let mut current = a.FirstUnicastAddress;
    while let Some(addr) = unsafe { current.as_ref() } {
        if addr.DadState == IpDadStatePreferred && addr.OnLinkPrefixLength <= 32 {
            if let Some(ip) = unsafe { ipv4(addr.Address) } {
                nic.ipv4 = ip.to_string();
                nic.mask = Ipv4Addr::from(
                    u32::MAX
                        .checked_shl(32 - u32::from(addr.OnLinkPrefixLength))
                        .unwrap_or(0),
                )
                .to_string();
                if !ip.is_link_local() && !ip.is_unspecified() { break; }
            }
        }
        current = addr.Next;
    }
    let mut current = a.FirstGatewayAddress;
    while let Some(addr) = unsafe { current.as_ref() } {
        if let Some(ip) = unsafe { ipv4(addr.Address) } {
            nic.gateway = ip.to_string();
            break;
        }
        current = addr.Next;
    }
    let mut current = a.FirstDnsServerAddress;
    while let Some(addr) = unsafe { current.as_ref() } {
        if let Some(ip) = unsafe { ipv4(addr.Address) } {
            nic.dns = ip.to_string();
            break;
        }
        current = addr.Next;
    }
    nic
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ethernet_type_alone_does_not_imply_a_physical_adapter() {
        let mut row = MIB_IF_ROW2 {
            Type: IF_TYPE_ETHERNET_CSMACD,
            PhysicalAddressLength: 6,
            ..Default::default()
        };
        assert!(!is_wired(&row));
        row.InterfaceAndOperStatusFlags._bitfield = 3;
        assert!(!is_wired(&row));
        row.InterfaceAndOperStatusFlags._bitfield = 1;
        assert!(is_wired(&row));
        row.Type = 71; // Wi-Fi
        assert!(!is_wired(&row));
    }

    #[test]
    fn read_live_adapters_without_requiring_a_link() {
        let list = adapters();
        assert!(list.windows(2).all(|w| w[0].up || !w[1].up));
        for nic in list {
            assert!(!nic.guid.is_empty());
            assert_ne!(nic.index, 0);
            assert_eq!(nic.mac.len(), 17);
            assert!(nic.ipv4.is_empty() || nic.ipv4.parse::<Ipv4Addr>().is_ok());
        }
    }
}
