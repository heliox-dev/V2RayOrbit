#!/bin/sh
# Use only on a disposable OpenWrt guest with the stock rpcd and uhttpd setup.
set -eu
[ "${ORBIT_TEST_DISPOSABLE:-}" = 1 ] || exit 1
case "${1:-}" in installed|removed) ;; *) exit 1 ;; esac
[ -z "$(uci changes rpcd)" ] || exit 1
for user in orbit_viewer orbit_outsider; do
    if uci -q get "rpcd.$user" >/dev/null || uci show rpcd | grep -q "username='$user'"; then
        exit 1
    fi
done

cleanup() {
    uci -q delete rpcd.orbit_viewer || :
    uci -q delete rpcd.orbit_outsider || :
    uci commit rpcd
    /etc/init.d/rpcd reload
}
trap cleanup EXIT
password="$(cat /proc/sys/kernel/random/uuid)"
hash="$(uhttpd -m "$password")"
for user in orbit_viewer orbit_outsider; do
    uci set "rpcd.$user=login"
    uci set "rpcd.$user.username=$user"
    uci set "rpcd.$user.password=$hash"
    uci add_list "rpcd.$user.read=luci-base"
done
uci add_list rpcd.orbit_viewer.read=luci-app-v2rayorbit
uci commit rpcd
/etc/init.d/rpcd reload
sleep 1

request() {
    wget -qO- --header='Content-Type: application/json' --post-data="$1" http://127.0.0.1/ubus
}
for user in anonymous orbit_outsider orbit_viewer; do
    sid=00000000000000000000000000000000
    if [ "$user" != anonymous ]; then
        sid="$(ubus call session login "{\"username\":\"$user\",\"password\":\"$password\"}" | jsonfilter -e '@.ubus_rpc_session')"
        [ "${#sid}" = 32 ] || exit 1
    fi
    result="$(request "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"call\",\"params\":[\"$sid\",\"v2rayorbit\",\"status\",{}]}")"
    code="$(echo "$result" | jsonfilter -e '@.result[0]' -e '@.error.code' || :)"
    echo "$user $code"
    if [ "$user" = orbit_viewer ] && [ "$1" = installed ]; then
        [ "$code" = 0 ] || exit 2
        [ -n "$(echo "$result" | jsonfilter -e '@.result[1].reason')" ] || exit 2
    else
        case "$code" in 6|-32002) ;; *) exit 3;; esac
    fi
done
