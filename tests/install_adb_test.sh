#!/bin/bash
# install_adb_test.sh APP INSTALL_SH BUSYBOX [INSTALL_PS1 PWSH]: the USB (adb) cases of an installer, with a fake adb
# (tests/fake_adb.sh: devices are folders) and a local fake server (the app's release + a platform-tools zip whose adb is the
# fake one). APP: apk (APK Store, GitHub Release) or ks (Keelson Store, store installer API). The same file lives in both repos.
# Cases: fresh install, upgrade keeps data, wrong SHA-256 pushes nothing, unauthorized / offline, several devices (no terminal:
# stop; a terminal: choose), card + device (choose), no /mnt/SDCARD/Apps, no sha256sum on the device, adb missing (downloaded,
# then used again), no unzip (fallback). Prints PASS/FAIL; exit 1 on a FAIL.
set -u
APP=$1; INST=$(readlink -f "$2"); BB=$(readlink -f "$3"); PS1F=${4:+$(readlink -f "$4")}; PW=${5:-}
HERE=$(cd "$(dirname "$0")" && pwd); FAKE=$HERE/fake_adb.sh; [ -f "$FAKE" ] || FAKE=$(dirname "$INST")/../tests/fake_adb.sh
T=$(mktemp -d); trap 'kill $SRV 2>/dev/null; chmod -R u+w "$T"; rm -rf "$T"' EXIT
fails=0; ok() { echo "PASS  $*"; }; bad() { echo "FAIL  $*"; fails=$((fails + 1)); }
case $APP in apk) DIR=ApkVisionStore ;; ks) DIR=KeelsonStore ;; *) echo "APP: apk|ks" >&2; exit 2 ;; esac

# --- the package (v2) and the platform-tools zip (platform-tools/adb = the fake adb)
W=$T/www; mkdir -p "$W/files" "$T/mk/Apps/$DIR/sub" "$T/pt/platform-tools"
echo 2.0.0 > "$T/mk/Apps/$DIR/VERSION"; echo '{"label":"x","launch":"launch.sh"}' > "$T/mk/Apps/$DIR/config.json"
printf '#!/bin/sh\n' > "$T/mk/Apps/$DIR/launch.sh"; head -c 300000 /dev/urandom > "$T/mk/Apps/$DIR/bin"; echo n > "$T/mk/Apps/$DIR/sub/f"
(cd "$T/mk" && zip -qrX "$W/files/pkg.zip" Apps); SUM=$(sha256sum "$W/files/pkg.zip" | cut -d' ' -f1)
cp "$FAKE" "$T/pt/platform-tools/adb"; chmod +x "$T/pt/platform-tools/adb"; (cd "$T/pt" && zip -qrX "$W/files/pt.zip" platform-tools)
PORT=$((20000 + RANDOM % 20000)); B=http://127.0.0.1:$PORT
python3 - "$W" "$PORT" "$SUM" <<'PY' &
import http.server, os, sys
W, P, SUM = sys.argv[1], int(sys.argv[2]), sys.argv[3]
class H(http.server.BaseHTTPRequestHandler):
    def log_message(s, *a): pass
    def send(s, code, body=b'', loc=None):
        s.send_response(code)
        if loc: s.send_header('Location', loc)
        s.send_header('Content-Length', str(len(body))); s.end_headers(); s.wfile.write(body)
    def do_GET(s):
        p = s.path.split('?')[0]; f = lambda n: open(os.path.join(W, 'files', n), 'rb').read()
        open(os.path.join(W, 'hits'), 'a').write(p + '\n')
        if p == '/pt/platform-tools-latest-linux.zip': return s.send(200, f('pt.zip'))
        for k in ('good', 'bad'):   # APK Store: the GitHub release page + downloads
            if p == '/web/%s/releases/latest' % k: return s.send(302, loc='/web/%s/releases/tag/v2.0.0' % k)
            if p == '/web/%s/releases/tag/v2.0.0' % k: return s.send(200, b'<a href="/x/releases/tag/v2.0.0">v2.0.0</a>')
            if p == '/web/%s/releases/download/v2.0.0/apk-store-2.0.0.zip' % k: return s.send(200, f('pkg.zip'))
            if p == '/web/%s/releases/download/v2.0.0/apk-store-2.0.0.zip.sha256' % k:
                return s.send(200, ((SUM if k == 'good' else '0' * 64) + '  apk-store-2.0.0.zip\n').encode())
            if p == '/ks/%s/latest.json' % k:   # Keelson Store: the installer API
                return s.send(200, ('{"version":"2.0.0","file":"keelson-store-2.0.0.zip","sha256":"%s"}' % (SUM if k == 'good' else '0' * 64)).encode())
            if p == '/ks/%s/latest.zip' % k: return s.send(302, loc='/cdn/keelson-store-2.0.0.zip')
        if p == '/cdn/keelson-store-2.0.0.zip': return s.send(200, f('pkg.zip'))
        s.send(404)
http.server.ThreadingHTTPServer(('127.0.0.1', P), H).serve_forever()
PY
SRV=$!; for i in $(seq 50); do curl -s "$B/x" >/dev/null && break; sleep 0.1; done
src() { [ $APP = apk ] && echo "APKS_WEB=$B/web/$1 APKS_API=$B/none" || echo "KS_API=$B/ks/$1"; }

# --- PATHs: busybox applets + curl (+ the fake adb); one without adb; one without unzip, with python3 (dash runs those two:
# this busybox is a "standalone shell" whose applets win over PATH)
bin() { local d=$T/bin-$1; shift; mkdir -p "$d"; for a in $("$BB" --list); do case " $* " in *" $a "*) ;; *) ln -sf "$BB" "$d/$a" ;; esac; done; ln -sf "$(command -v curl)" "$d/curl"; echo "$d"; }
P_ADB=$(bin adb); ln -sf "$FAKE" "$P_ADB/adb"
P_NOADB=$(bin noadb)
P_NOUNZIP=$(bin nounzip unzip); ln -sf "$FAKE" "$P_NOUNZIP/adb"; ln -sf "$(command -v python3)" "$P_NOUNZIP/python3"; rm -f "$P_NOUNZIP/busybox"
DASH=$(command -v dash)
n=0
newfa() { n=$((n + 1)); FA=$T/fa-$n; mkdir -p "$FA" "$T/home-$n"; : > "$FA/devices"; CACHE=$T/home-$n/.cache; MOUNTS="$T/none-$n/*"; }
dev() {   # dev SERIAL [STATE]: a device with a card (Apps/, another app, the user's data)
    mkdir -p "$FA/$1/mnt/SDCARD/Apps/Other" "$FA/$1/mnt/SDCARD/Data/u"; echo keep > "$FA/$1/mnt/SDCARD/Apps/Other/x"; echo mine > "$FA/$1/mnt/SDCARD/Data/u/save"
    printf '%s\t%s\n' "$1" "${2:-device}" >> "$FA/devices"
}
tree() { (cd "$1" && find . -type f -exec sha256sum {} + | sort); }
same() { local z=$T/unz; rm -rf "$z"; mkdir -p "$z"; (cd "$z" && unzip -q "$W/files/pkg.zip"); diff <(tree "$z/Apps/$DIR") <(tree "$1/Apps/$DIR") >/dev/null; }
pushes() { grep -c ' push ' "$FA/log" 2>/dev/null; }
SHX="$BB sh"
run() {   # run PATH SRC [args]: install.sh, no terminal
    local p=$1 s=$2; shift 2
    env -i PATH="$p" HOME="$T/home-$n" FAKEADB="$FA" KEELSON_MOUNTS="$MOUNTS" KEELSON_PT_URL="$B/pt/platform-tools-latest-linux.zip" $(src "$s") \
        $SHX "$INST" "$@" </dev/null >"$T/out" 2>&1
}
runtty() {   # runtty ANSWER PATH SRC [args]: with a terminal that answers ANSWER
    local a=$1 p=$2 s=$3; shift 3
    printf 'exec env -i PATH="%s" HOME="%s" FAKEADB="%s" KEELSON_MOUNTS="%s" %s %s "%s" %s\n' "$p" "$T/home-$n" "$FA" "$MOUNTS" "$(src "$s")" "$SHX" "$INST" "$*" > "$T/tty.sh"
    printf '%s\n' "$a" | script -qec "sh $T/tty.sh" /dev/null >"$T/out" 2>&1
}

newfa; dev SER1; run "$P_ADB" good adb
D=$FA/SER1/mnt/SDCARD; same "$D" && grep -q 'Checked 5 files on the device (sha256): all match' "$T/out" && grep -q 'shell sync' "$FA/log" && [ "$(cat "$D/Data/u/save")" = mine ] \
    && ok "adb: fresh install, every file checked by sha256, sync" || bad "adb fresh $(cat "$T/out")"
newfa; dev SER1; mkdir -p "$FA/SER1/mnt/SDCARD/Apps/$DIR"; echo 1.0 > "$FA/SER1/mnt/SDCARD/Apps/$DIR/VERSION"; echo mine > "$FA/SER1/mnt/SDCARD/Apps/$DIR/settings.json"
b=$(tree "$FA/SER1/mnt/SDCARD/Apps/Other"); run "$P_ADB" good
D=$FA/SER1/mnt/SDCARD/Apps; [ "$(cat "$D/$DIR/VERSION")" = 2.0.0 ] && [ "$(cat "$D/$DIR/settings.json")" = mine ] && [ "$b" = "$(tree "$D/Other")" ] \
    && ok "adb (found by itself, no argument): upgrade, the app's own files and other apps kept" || bad "adb upgrade $(cat "$T/out")"
newfa; dev SER1; b=$(tree "$FA/SER1"); run "$P_ADB" bad adb
[ "$b" = "$(tree "$FA/SER1")" ] && [ "$(pushes)" = 0 ] && grep -q 'SHA-256 mismatch' "$T/out" && ! ls "$CACHE/keelson-install" | grep -q work && ok "adb: wrong SHA-256: nothing pushed, work folder removed" || bad "adb badsum $(cat "$T/out")"
newfa; dev SER1 unauthorized; run "$P_ADB" good
[ "$(pushes)" = 0 ] && grep -q 'unauthorized' "$T/out" && grep -q 'if the device.s screen asks, allow it' "$T/out" && ok "adb: unauthorized: what to do, nothing pushed" || bad "unauth $(cat "$T/out")"
newfa; dev SER1 offline; run "$P_ADB" good adb
[ "$(pushes)" = 0 ] && grep -q 'is offline: unplug and plug' "$T/out" && ok "adb: offline: what to do" || bad "offline $(cat "$T/out")"
newfa; dev SER1; dev SER2; run "$P_ADB" good
[ "$(pushes)" = 0 ] && grep -q 'SER1' "$T/out" && grep -q 'SER2' "$T/out" && grep -q 'cannot ask (no terminal)' "$T/out" && ok "2 devices, no terminal: both listed, stopped, nothing pushed" || bad "2 dev notty $(cat "$T/out")"
newfa; dev SER1; dev SER2; runtty 2 "$P_ADB" good
same "$FA/SER2/mnt/SDCARD" && [ ! -e "$FA/SER1/mnt/SDCARD/Apps/$DIR" ] && ok "2 devices, a terminal: the chosen one (2) installed, the other untouched" || bad "2 dev tty $(cat "$T/out")"
newfa; dev SER1; mkdir -p "$T/mnt-$n/CARD/Apps"; MOUNTS="$T/mnt-$n/*"; runtty 1 "$P_ADB" good
same "$T/mnt-$n/CARD" && [ "$(pushes)" = 0 ] && grep -q 'SD card: ' "$T/out" && grep -q 'TrimUI on USB (adb): SER1' "$T/out" && ok "card + device: both offered, the card chosen (1), nothing pushed" || bad "card+adb 1 $(cat "$T/out")"
newfa; dev SER1; mkdir -p "$T/mnt-$n/CARD/Apps"; MOUNTS="$T/mnt-$n/*"; runtty 2 "$P_ADB" good
same "$FA/SER1/mnt/SDCARD" && [ ! -e "$T/mnt-$n/CARD/Apps/$DIR" ] && ok "card + device: the device chosen (2), the card untouched" || bad "card+adb 2 $(cat "$T/out")"
newfa; mkdir -p "$FA/SER1/mnt"; printf 'SER1\tdevice\n' > "$FA/devices"; run "$P_ADB" good adb
[ "$(pushes)" = 0 ] && grep -q 'has no /mnt/SDCARD/Apps' "$T/out" && ok "device without /mnt/SDCARD/Apps: refused before writing" || bad "nosdcard $(cat "$T/out")"
newfa; dev SER1; env -i PATH="$P_ADB" HOME="$T/home-$n" FAKEADB="$FA" FAKEADB_NOSHA=1 KEELSON_MOUNTS="$MOUNTS" $(src good) $SHX "$INST" adb </dev/null >"$T/out" 2>&1
same "$FA/SER1/mnt/SDCARD" && grep -q 'Checked 5 files on the device (size): all match' "$T/out" && ok "device without sha256sum: files checked by size" || bad "nosha $(cat "$T/out")"
newfa; dev SER1; SHX=$DASH run "$P_NOADB" good adb
same "$FA/SER1/mnt/SDCARD" && grep -q "Downloaded adb: from $B/pt/platform-tools-latest-linux.zip — kept in $CACHE/keelson-install/platform-tools" "$T/out" && [ -x "$CACHE/keelson-install/platform-tools/adb" ] \
    && ok "adb missing: platform-tools downloaded into the user's cache, said where from / where to, then installed" || bad "noadb $(cat "$T/out")"
rm -rf "$FA/SER1/mnt/SDCARD/Apps/$DIR"; : > "$W/hits"; SHX=$DASH run "$P_NOADB" good adb
same "$FA/SER1/mnt/SDCARD" && ! grep -q platform-tools "$W/hits" && ok "adb missing, second run: the downloaded adb used again (no download)" || bad "noadb 2 $(cat "$T/out")"
newfa; dev SER1; SHX=$DASH run "$P_NOUNZIP" good adb
same "$FA/SER1/mnt/SDCARD" && ok "no unzip: python3 zipfile used instead, installed" || bad "nounzip $(cat "$T/out")"

if [ -n "$PW" ]; then
    psrun() {   # psrun SRC [ENV...]: install.ps1, adb in PATH unless NOADB=1
        local s=$1; shift
        local p=$P_ADB; [ "${NOADB:-}" = 1 ] && p=$P_NOADB
        env -i PATH="$p:$(dirname "$(readlink -f "$PW")")" HOME="$T/home-$n" FAKEADB="$FA" KEELSON_MOUNTS="$MOUNTS" KEELSON_PT_URL="$B/pt/platform-tools-latest-linux.zip" $(src "$s") "$@" \
            "$PW" -NoProfile -NonInteractive -Command "Get-Content -Raw '$PS1F' | Invoke-Expression" </dev/null >"$T/out" 2>&1
    }
    newfa; dev SER1; psrun good KEELSON_TARGET=adb
    same "$FA/SER1/mnt/SDCARD" && grep -q 'Checked 5 files on the device (sha256): all match' "$T/out" && ok "ps1 adb: fresh install, checked by sha256" || bad "ps1 fresh $(cat "$T/out")"
    newfa; dev SER1; mkdir -p "$FA/SER1/mnt/SDCARD/Apps/$DIR"; echo mine > "$FA/SER1/mnt/SDCARD/Apps/$DIR/settings.json"; psrun good
    [ "$(cat "$FA/SER1/mnt/SDCARD/Apps/$DIR/VERSION")" = 2.0.0 ] && [ "$(cat "$FA/SER1/mnt/SDCARD/Apps/$DIR/settings.json")" = mine ] && [ "$(cat "$FA/SER1/mnt/SDCARD/Data/u/save")" = mine ] \
        && ok "ps1 adb (found by itself): upgrade keeps data" || bad "ps1 upgrade $(cat "$T/out")"
    newfa; dev SER1; b=$(tree "$FA/SER1"); psrun bad KEELSON_TARGET=adb
    [ "$b" = "$(tree "$FA/SER1")" ] && [ "$(pushes)" = 0 ] && grep -q 'SHA-256 mismatch' "$T/out" && ok "ps1 adb: wrong SHA-256: nothing pushed" || bad "ps1 badsum $(cat "$T/out")"
    newfa; dev SER1 unauthorized; psrun good
    [ "$(pushes)" = 0 ] && grep -q 'if the device.s screen asks, allow it' "$T/out" && ok "ps1 adb: unauthorized: what to do" || bad "ps1 unauth $(cat "$T/out")"
    newfa; dev SER1; dev SER2; psrun good
    [ "$(pushes)" = 0 ] && grep -q 'SER2' "$T/out" && grep -q 'cannot ask' "$T/out" && ok "ps1: 2 devices, no terminal: listed, stopped" || bad "ps1 2dev $(cat "$T/out")"
    newfa; dev SER1; NOADB=1 psrun good KEELSON_TARGET=adb
    same "$FA/SER1/mnt/SDCARD" && grep -q 'Downloaded adb: from' "$T/out" && ok "ps1: adb missing: platform-tools downloaded, then installed" || bad "ps1 noadb $(cat "$T/out")"
fi
[ $fails = 0 ] && echo "ADB-TEST PASS" || echo "ADB-TEST $fails FAILED"
exit $((fails > 0))
