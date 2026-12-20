use rj_ipc::Adapter;
use serde_json::Value;
use std::{fs, net::Ipv4Addr, process::Command};
pub fn clock() -> String {
    let t = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    format!("{:02}:{:02}:{:02}", t.hour(), t.minute(), t.second())
}
fn ip(args: &[&str]) -> Vec<Value> {
    Command::new("/usr/sbin/ip")
        .args(["-j", "-4"])
        .args(args)
        .output()
        .ok()
        .and_then(|o| serde_json::from_slice(&o.stdout).ok())
        .unwrap_or_default()
}
pub fn adapters() -> Vec<Adapter> {
    let addresses = ip(&["addr", "show"]);
    let routes = ip(&["route", "show", "default"]);
    let mut list = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/class/net") else {
        return list;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let read = |key: &str| {
            fs::read_to_string(path.join(key))
                .unwrap_or_default()
                .trim()
                .to_owned()
        };
        if !path.join("device").exists()
            || path.join("wireless").exists()
            || path.join("phy80211").exists()
            || read("type") != "1"
        {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let mut a = Adapter {
            guid: name.clone(),
            name: name.clone(),
            description: "以太网".into(),
            up: read("carrier") == "1",
            mac: read("address"),
            index: read("ifindex").parse().unwrap_or_default(),
            ..Default::default()
        };
        if let Some(addr) = addresses
            .iter()
            .find(|v| v["ifname"] == name)
            .and_then(|v| v["addr_info"].as_array())
            .and_then(|v| v.first())
        {
            a.ipv4 = addr["local"].as_str().unwrap_or_default().into();
            if let Some(bits) = addr["prefixlen"].as_u64().filter(|n| *n <= 32) {
                a.mask =
                    Ipv4Addr::from(u32::MAX.checked_shl(32 - bits as u32).unwrap_or(0)).to_string();
            }
        }
        if let Some(route) = routes.iter().find(|v| v["dev"] == name) {
            a.gateway = route["gateway"].as_str().unwrap_or_default().into();
        }
        if a.up {
            if let Ok(out) = Command::new("/usr/bin/nmcli")
                .args(["-g", "IP4.DNS", "device", "show", &name])
                .output()
            {
                a.dns = String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .find(|s| s.parse::<Ipv4Addr>().is_ok())
                    .unwrap_or_default()
                    .into();
            }
        }
        list.push(a);
    }
    list.sort_by_key(|a| a.index);
    list
}
