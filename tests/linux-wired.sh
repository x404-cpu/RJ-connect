#!/usr/bin/env bash
# Exercise the embedded helper with a fake NetworkManager. No network changes.
set -euo pipefail
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export XDG_RUNTIME_DIR=$tmp RJ_GUID=rj-test RJ_ADDR=192.0.2.7 RJ_PREFIX=24 RJ_GW=192.0.2.1
export original_id=abcdefab-cdef-4abc-8def-abcdefabcdef
echo 1 > "$tmp/carrier"
sed -e 's|/usr/bin/nmcli|"$XDG_RUNTIME_DIR/mock"|g' \
    -e 's|/sys/class/net/$dev/carrier|$XDG_RUNTIME_DIR/carrier|' \
    crates/rj-daemon/src/wired.sh > "$tmp/helper"
cat > "$tmp/mock" <<'MOCK'
#!/usr/bin/env bash
set -eu
cd "$XDG_RUNTIME_DIR"
shift 2
echo "$*" >> calls
case "$*" in
    '-g IP4.ADDRESS '*) echo "${addr:-$RJ_ADDR/$RJ_PREFIX}" ;;
    '-g IP4.GATEWAY '*) echo "${gw:-$RJ_GW}" ;;
    '-g IP4.DNS '*) echo "${dns:-223.5.5.5}" ;;
    '-g GENERAL.CON-UUID '*) cat active ;;
    '-g CONNECTIONS.AVAILABLE-CONNECTIONS '*) echo "$original_id | Wired" ;;
    '-g ipv4.method '*) echo "${method:-auto}" ;;
    '-g connection.type '*) echo 802-3-ethernet ;;
    'connection add '*) ;;
    'connection up uuid '*)
        echo "$4" > active
        if [[ ${fail:-0} == 1 && $4 != "$original_id" ]]; then exit 1; fi ;;
    'connection delete uuid '*) ;;
    *) exit 2 ;;
esac
MOCK
chmod +x "$tmp/mock"
echo "$original_id" > "$tmp/active"
bash "$tmp/helper" </dev/null
grep -q 'save no .*ipv4.addresses 192.0.2.7/24 ipv4.gateway 192.0.2.1' "$tmp/calls"
grep -q 'connection delete uuid' "$tmp/calls"
[[ $(cat "$tmp/active") == "$original_id" ]]
if fail=1 bash "$tmp/helper" </dev/null; then exit 1; fi
[[ $(cat "$tmp/active") == "$original_id" ]]
for field in addr gw dns; do
    if env "$field=invalid" bash "$tmp/helper" </dev/null; then exit 1; else [[ $? == 23 ]]; fi
    [[ $(cat "$tmp/active") == "$original_id" ]]
done
: > "$tmp/calls"
if method=manual bash "$tmp/helper" </dev/null; then exit 1; fi
! grep -q 'connection add' "$tmp/calls" || exit 1

# Carrier is up, but DHCP has timed out and no profile is active.
: > "$tmp/active"
bash "$tmp/helper" </dev/null
[[ $(cat "$tmp/active") == "$original_id" ]]
grep -q 'connection delete uuid' "$tmp/calls"
