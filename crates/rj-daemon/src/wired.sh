# Embedded by the daemon. stdin is a lifetime pipe, not a command stream.
set -euo pipefail
export LC_ALL=C
dev=$RJ_GUID
nm() { /usr/bin/nmcli --wait 15 "$@" </dev/null; }
active() { nm -g GENERAL.CON-UUID device show "$dev"; }

# Serialize rollback with rapid reconnects, even across daemon restarts.
exec 9>"${XDG_RUNTIME_DIR:?}/rj-connect-wired.lock"
/usr/bin/flock -w 35 9
initial=$(active)
original=$initial
# DHCP may have timed out before EAP succeeds. Only use a unique
# compatible profile supplied by NetworkManager for this device.
if [[ -z $initial || $initial == -- ]]; then
    available=$(nm -g CONNECTIONS.AVAILABLE-CONNECTIONS device show "$dev")
    [[ $available != *$'\n'* ]] || exit 21
    original=${available%% *}
fi
[[ $original =~ ^[[:xdigit:]-]{36}$ ]]
[[ $(nm -g ipv4.method connection show uuid "$original") == auto ]]
[[ $(nm -g connection.type connection show uuid "$original") == 802-3-ethernet ]]
[[ $(cat "/sys/class/net/$dev/carrier") == 1 ]]
uuid=$(cat /proc/sys/kernel/random/uuid)
name="RJ-Connect-$uuid"
created=0
attempted=0
cleanup() {
    trap - EXIT HUP TERM INT
    set +e
    if (( created )); then
        current=$(active)
        # Leave a different connection selected by the user alone.
        if (( attempted )) && [[ $current == "$uuid" || -z $current || $current == -- ]]; then
            /usr/bin/nmcli --wait 0 connection up uuid "$original" ifname "$dev"
        fi
        nm connection delete uuid "$uuid"
    fi
}
trap cleanup EXIT
trap 'exit 1' HUP TERM INT
# A device still waiting for DHCP cannot reliably accept "device modify".
# Keep the existing MAC so switching IP configuration preserves EAP identity.
nm connection add type ethernet ifname "$dev" con-name "$name" save no \
    connection.uuid "$uuid" connection.autoconnect no \
    802-3-ethernet.cloned-mac-address preserve \
    ipv4.method manual ipv4.addresses "$RJ_ADDR/$RJ_PREFIX" \
    ipv4.gateway "$RJ_GW" ipv4.route-metric 1 ipv4.dad-timeout 3000 \
    ipv4.may-fail no ipv4.dns 223.5.5.5 ipv4.ignore-auto-dns yes
created=1
current=$(active)
[[ $current == "$initial" || $current == "$original" ]] || exit 22
attempted=1
nm connection up uuid "$uuid" ifname "$dev"
[[ $(active) == "$uuid" ]]
for field in ADDRESS GATEWAY DNS; do
    case $field in
        ADDRESS) expected="$RJ_ADDR/$RJ_PREFIX" ;;
        GATEWAY) expected="$RJ_GW" ;;
        DNS) expected=223.5.5.5 ;;
    esac
    nm -g "IP4.$field" device show "$dev" | grep -Fx "$expected" >/dev/null || exit 23
done
while true; do
    if IFS= read -r -t 3; then break; else status=$?; fi
    (( status > 128 )) || break
    [[ $(active) == "$uuid" ]] || exit 1
done
