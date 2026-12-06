#!/bin/sh
# A fake adb for the installer tests. FAKEADB=<dir>: <dir>/devices holds "SERIAL<TAB>STATE" lines; device SERIAL's file system
# is <dir>/SERIAL (its /mnt/SDCARD is <dir>/SERIAL/mnt/SDCARD); every call is logged to <dir>/log. FAKEADB_NOSHA=1: the device
# has no sha256sum. Knows: version, start-server, devices, -s SERIAL shell CMD, -s SERIAL push LOCAL REMOTE.
D=${FAKEADB:?}; echo "$*" >> "$D/log"
case ${1:-} in
    version) echo "Android Debug Bridge version 1.0.41 (fake)"; exit 0 ;;
    start-server) exit 0 ;;
    devices) printf 'List of devices attached\r\n'; [ -f "$D/devices" ] && sed 's/$/\r/' "$D/devices"; printf '\r\n'; exit 0 ;;
    -s) S=$2; shift 2 ;;
    *) echo "fake adb: unknown: $*" >&2; exit 1 ;;
esac
st=$(grep "^$S	" "$D/devices" 2>/dev/null | cut -f2)
[ -n "$st" ] || { echo "adb: device '$S' not found" >&2; exit 1; }
[ "$st" = device ] || { echo "adb: device $st" >&2; exit 1; }
R=$D/$S
case $1 in
    shell)
        shift; cmd=$(printf '%s' "$*" | sed "s#/mnt/#$R/mnt/#g")
        [ "${FAKEADB_NOSHA:-}" = 1 ] && cmd="sha256sum() { return 127; }; $cmd"
        sh -c "$cmd" | sed 's/$/\r/' ;;
    push)
        [ -f "$2" ] || { echo "adb: error: cannot stat '$2'" >&2; exit 1; }
        cp "$2" "$R$3" 2>/dev/null || { echo "adb: error: failed to copy '$2' to '$3'" >&2; exit 1; }
        echo "$2: 1 file pushed, 0 skipped." ;;
    *) echo "fake adb: unknown: $*" >&2; exit 1 ;;
esac
