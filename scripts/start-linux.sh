#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")"
if [[ ! -x ./RuijieConnect ]]; then
    cd ../target/release
fi
if (( EUID == 0 )); then
    echo "请以普通桌面用户运行此脚本。" >&2
    exit 1
fi
if [[ ${1:-} == --shutdown ]]; then
    exec ./RuijieConnect --shutdown
fi
if [[ ! -x ./rj-daemon || ! -x ./RuijieConnect ]]; then
    echo "请先运行 cargo build --release --workspace" >&2
    exit 1
fi
if ! getcap ./rj-daemon | grep -q 'cap_net_raw=ep'; then
    echo "仅为 rj-daemon 授予收发以太网认证帧所需的 CAP_NET_RAW。"
    chmod 700 ./rj-daemon
    sudo setcap cap_net_raw=ep "$PWD/rj-daemon"
fi
exec ./RuijieConnect
