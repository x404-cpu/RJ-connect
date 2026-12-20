# RJ Connect

## Linux 图形客户端

保留 GPUI 前端和独立的用户级 rj-daemon。首次打开自动启动后台，关闭窗口后后台继续认证和重连，再次启动界面可查看同一会话。请勿同时运行命令行认证客户端。

### 启动

预编译目录中运行 `./start-linux.sh`。首次启动或替换后台二进制后，脚本通过 sudo setcap 仅给 rj-daemon 授予 CAP_NET_RAW，GUI 始终以普通用户运行。请在支持文件能力的本地文件系统上运行。若已手动启动无权限的后台，请先关闭界面，运行 `./start-linux.sh --shutdown` 再启动。

选择已接线的网卡，输入账号和密码并选择运营商。无需先获得 IPv4 地址。默认使用系统网络设置。请勿在同一网卡同时启用系统 802.1X 认证。关闭界面后可用 `./start-linux.sh --shutdown` 下线并退出后台。

### 认证后自动配置 IPv4

在设置 → 有线网络配置中保存学校分配的 IPv4 地址、子网掩码和默认网关，再重新连接。三项全部清空并保存即可在下次连接时停用。需要 NetworkManager、nmcli、bash、flock 和当前用户的网络连接管理权限，原有线连接应使用自动获取 IPv4。

认证通过后后台创建仅驻留内存的临时以太网连接，配置上述地址、默认路由（metric 1）和阿里公共 DNS 223.5.5.5。Linux 版使用系统 DNS 解析机制，不强制 Windows 版的 DoH。断开认证后删除临时连接、重新激活原 DHCP 配置。仅关闭 GUI 不会下线。若用户已手动切换到其他连接，后台不会强制切回。

### 从源码构建

需要 Rust stable、C/C++ 编译器、pkg-config、Fontconfig、FreeType、X11 和 xkbcommon 开发库，以及 X11 或 XWayland 桌面。Fedora 可使用以下命令。

```sh
sudo dnf install gcc gcc-c++ make pkgconf-pkg-config fontconfig-devel freetype-devel libxkbcommon-devel libxkbcommon-x11-devel libX11-devel libxcb-devel libcap iproute iputils libsecret
cargo test --workspace --locked
cargo build --release --workspace --locked
./scripts/start-linux.sh
```

Linux 使用按用户隔离的 Unix 套接字，双方校验 UID。设置与日志位于 `$XDG_CONFIG_HOME/rj-connect`（默认 `~/.config/rj-connect`）。默认不保存密码。勾选记住密码需安装 secret-tool 和已解锁的 Secret Service 密钥环。未记住的密码仅在后台进程存活期间可用于重连。DNS 诊断使用 NetworkManager 的 nmcli 获取所选网卡的 DNS。

当前不含 Linux 托盘、开机前系统服务和内置更新器。Windows 继续使用 build.ps1。

## Linux 有线认证

独立的 C 命令行客户端可用于排查认证问题，复用同一认证、心跳和下线逻辑。

在使用 glibc 的 Linux 上安装 GCC 和 GNU Make。Ubuntu 或 Debian 可使用 `sudo apt install build-essential`。在仓库根目录执行以下命令。

```sh
make
make test
ip -br link
```

插好网线，将下方的 enp3s0 换成已启用的有线网卡名。检查命令只打开套接字，不发送认证包。原始套接字需要 CAP_NET_RAW 权限，下面用 sudo 临时运行。

```sh
sudo ./build/rj-connect --check enp3s0
sudo ./build/rj-connect enp3s0 '你的账号' 0
```

最后一位选择服务，0 为校园网，1 为联通，2 为移动，3 为电信。按提示输入密码，输入时不会回显。账号和密码应能转换为 GBK，各限 64 字节。保持终端运行，按 Ctrl+C 下线。若认证成功后未分配 IP，请检查系统的 DHCP 设置。

离线测试覆盖报文和模拟会话。实际登录需要接入支持该认证协议的网络。Windows 构建仍使用原有的 build.ps1。
