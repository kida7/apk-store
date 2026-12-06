#!/bin/bash
# tests/install_test.sh BUSYBOX [PWSH]: install.sh under busybox sh (and install.ps1 under pwsh when given) on fake cards, against a
# local fake GitHub API: releases/latest (indented JSON), asset API urls that need the token and 302 to a storage host (which
# must NOT receive the token), browser_download_url for a public repo. Prints PASS/FAIL; exit 1 on a FAIL.
set -u
BB=$(readlink -f "$1"); PW=${2:-}; R=$(cd "$(dirname "$0")/.." && pwd)
T=$(mktemp -d); trap 'kill $SRV 2>/dev/null; chmod -R u+w "$T"; rm -rf "$T"' EXIT
fails=0; ok() { echo "PASS  $*"; }; bad() { echo "FAIL  $*"; fails=$((fails + 1)); }

w=$T/mk; mkdir -p "$w/Apps/ApkVisionStore/sub" "$T/files"
echo 1.0.1 > "$w/Apps/ApkVisionStore/VERSION"; echo '{"label":"APK Store"}' > "$w/Apps/ApkVisionStore/config.json"
printf '#!/bin/sh\n' > "$w/Apps/ApkVisionStore/launch.sh"; head -c 200000 /dev/urandom > "$w/Apps/ApkVisionStore/apkvision-store"; echo n > "$w/Apps/ApkVisionStore/sub/f"
(cd "$w" && zip -qrX "$T/files/apk-store-1.0.1.zip" Apps)
(cd "$T/files" && sha256sum apk-store-1.0.1.zip > apk-store-1.0.1.zip.sha256)
PORT=$((20000 + RANDOM % 20000)); B=http://127.0.0.1:$PORT
python3 - "$T" "$PORT" <<'PY' &
import http.server, json, os, sys
T, P = sys.argv[1], int(sys.argv[2]); B = 'http://127.0.0.1:%d' % P
GOOD = 'Bearer good-token'
NAMES = {'11': 'apk-store-1.0.1.zip', '12': 'apk-store-1.0.1.zip.sha256'}
def kind_of(base): return base[len(B) + 1:].split('/')[0]
def rel(base):
    return {'url': base + '/releases/1', 'tag_name': 'v1.0.1', 'body': 'notes, with commas', 'assets': [
        {'url': base + '/releases/assets/%s' % i, 'id': int(i), 'name': n, 'uploader': {'url': B + '/users/bot'},
         'browser_download_url': B + '/web/' + kind_of(base) + '/releases/download/v1.0.1/' + n} for i, n in NAMES.items()]}
class H(http.server.BaseHTTPRequestHandler):
    def log_message(s, *a): pass
    def send(s, code, body=b'', ctype='application/json', loc=None):
        s.send_response(code)
        if loc: s.send_header('Location', loc)
        s.send_header('Content-Type', ctype); s.send_header('Content-Length', str(len(body))); s.end_headers(); s.wfile.write(body)
    def do_GET(s):
        auth = s.headers.get('Authorization'); p = s.path.split('?')[0]
        for kind in ('private', 'public', 'badsum'):
            base = B + '/' + kind + '/repos/kida7/apk-store'
            if p.startswith('/' + kind + '/'):
                if kind != 'public' and auth != GOOD: return s.send(404, b'{"message":"Not Found"}')
                q = p[len('/' + kind + '/repos/kida7/apk-store'):]
                if q == '/releases/latest': return s.send(200, json.dumps(rel(base), indent=2).encode())
                if q.startswith('/releases/assets/') and s.headers.get('Accept') == 'application/octet-stream':
                    n = NAMES.get(q.rsplit('/', 1)[1])
                    # another host name, as GitHub's storage host is: curl must not carry the token there
                    if n: return s.send(302, loc='http://localhost:%d/storage/%s/%s?sig=x' % (P, kind, n))
                return s.send(404)
        if p.startswith('/web/') and p.split('/')[2] in ('public', 'badsum'):
            kind = p.split('/')[2]; q = p[len('/web/' + kind):]
            if q == '/releases/latest': return s.send(302, loc='/web/%s/releases/tag/v1.0.1' % kind)
            if q == '/releases/tag/v1.0.1': return s.send(200, b'<a href="/kida7/apk-store/releases/tag/v1.0.1">v1.0.1</a>', 'text/html')
            if q.startswith('/releases/download/v1.0.1/'): n = q.rsplit('/', 1)[1]
            else: return s.send(404)
        elif p.startswith('/storage/'):   # GitHub's storage host refuses a request that carries the token
            if auth: return s.send(400, b'only one auth mechanism allowed')
            kind, n = p.split('/')[2:4]
        else:
            return s.send(404)
        data = open(os.path.join(T, 'files', n), 'rb').read()
        if kind == 'badsum' and n.endswith('.sha256'): data = b'0' * 64 + b'  ' + n[:-7].encode() + b'\n'
        s.send(200, data, 'application/octet-stream')
http.server.ThreadingHTTPServer(('127.0.0.1', P), H).serve_forever()
PY
SRV=$!; for i in $(seq 50); do curl -s "$B/x" >/dev/null && break; sleep 0.1; done

bin() { local d=$T/bin-$1; shift; mkdir -p "$d"; for a in $("$BB" --list); do case " $* " in *" $a "*) ;; *) ln -sf "$BB" "$d/$a" ;; esac; done; echo "$d"; }
P_CURL=$(bin curl wget); ln -sf "$(command -v curl)" "$P_CURL/curl"   # busybox applets + curl, no gh
P_WGET=$(bin wget)
P_NOUNZIP=$(bin nounzip unzip); ln -sf "$(command -v curl)" "$P_NOUNZIP/curl"; rm -f "$P_NOUNZIP/busybox"
card() { local c=$T/card-$1; mkdir -p "$c/Apps/Other"; echo keep > "$c/Apps/Other/x"; echo "$c"; }
tree() { (cd "$1" && find . -type f -exec sha256sum {} + | sort); }
SH_BIN="$BB sh"
run() { local p=$1 api=$2 tok=$3; shift 3; env -i PATH="$p" APKS_API="$api" APKS_WEB="${WEB:-$B/web/public}" ${tok:+GH_TOKEN=$tok} $SH_BIN "$R/install.sh" "$@" </dev/null >"$T/out" 2>&1; }
same() { local z=$T/unz; rm -rf "$z"; mkdir -p "$z"; (cd "$z" && unzip -q "$T/files/apk-store-1.0.1.zip"); diff <(tree "$z/Apps/ApkVisionStore") <(tree "$1/Apps/ApkVisionStore") >/dev/null; }
noleft() { ! ls -a "$1" | grep -q '^\.apkstore-install'; }

C=$(card priv); run "$P_CURL" "$B/private/repos/kida7/apk-store" good-token "$C"; rc=$?
[ $rc = 0 ] && same "$C" && noleft "$C" && ok "private repo + token: installed from the asset API (302 to storage, token not sent there)" || bad "private rc=$rc $(cat "$T/out")"
grep -q 'good-token' "$T/out" && bad "the token was printed" || ok "the token is never printed"
C=$(card up); mkdir -p "$C/Apps/ApkVisionStore"; echo 1.0.0 > "$C/Apps/ApkVisionStore/VERSION"; echo mine > "$C/Apps/ApkVisionStore/settings.json"; b=$(tree "$C/Apps/Other")
run "$P_CURL" "$B/private/repos/kida7/apk-store" good-token "$C"; rc=$?
[ $rc = 0 ] && [ "$(cat "$C/Apps/ApkVisionStore/VERSION")" = 1.0.1 ] && [ "$(cat "$C/Apps/ApkVisionStore/settings.json")" = mine ] && [ "$b" = "$(tree "$C/Apps/Other")" ] \
    && ok "upgrade: package files replaced, the app's own settings and other apps kept" || bad "upgrade rc=$rc $(cat "$T/out")"
C=$(card sum); b=$(tree "$C"); run "$P_CURL" "$B/badsum/repos/kida7/apk-store" good-token "$C"; rc=$?
[ $rc != 0 ] && [ "$b" = "$(tree "$C")" ] && noleft "$C" && grep -q 'SHA-256 mismatch' "$T/out" && ok "wrong SHA-256: stopped, card unchanged, temp removed" || bad "badsum rc=$rc $(cat "$T/out")"
C=$(card notok); run "$P_CURL" "$B/private/repos/kida7/apk-store" "" "$C"; rc=$?
[ $rc = 0 ] && same "$C" && ok "no token, curl: installed from the github.com release page (tag from the redirect, no API call)" || bad "no token rc=$rc $(cat "$T/out")"
C=$(card websum); b=$(tree "$C"); WEB=$B/web/badsum run "$P_CURL" "" "" "$C"; rc=$?
[ $rc != 0 ] && [ "$b" = "$(tree "$C")" ] && noleft "$C" && grep -q 'SHA-256 mismatch' "$T/out" && ok "no token, wrong SHA-256: stopped, card unchanged" || bad "web badsum rc=$rc $(cat "$T/out")"
C=$(card down); b=$(tree "$C"); WEB=$B/web/nowhere run "$P_CURL" "" "" "$C"; rc=$?
[ $rc != 0 ] && [ "$b" = "$(tree "$C")" ] && grep -q 'cannot reach GitHub' "$T/out" && ok "GitHub unreachable: a clear message, card unchanged" || bad "unreachable rc=$rc $(cat "$T/out")"
C=$(card badtok); run "$P_CURL" "$B/private/repos/kida7/apk-store" wrong-token "$C"; rc=$?
[ $rc != 0 ] && grep -q 'the token cannot read kida7/apk-store' "$T/out" && ok "a token without access: a clear message" || bad "bad token rc=$rc $(cat "$T/out")"
C=$(card pub); run "$P_WGET" "$B/public/repos/kida7/apk-store" "" "$C"; rc=$?
[ $rc = 0 ] && same "$C" && ok "no token, busybox wget: installed (tag read from the release page)" || bad "public rc=$rc $(cat "$T/out")"
C=$(card ro); chmod a-w "$C"; run "$P_CURL" "$B/private/repos/kida7/apk-store" good-token "$C"; rc=$?; chmod u+w "$C"
[ $rc != 0 ] && grep -q 'cannot write to the card' "$T/out" && ok "read-only card: a clear message" || bad "ro rc=$rc $(cat "$T/out")"
# this busybox may be a "standalone shell" (its applets win over PATH): the missing-tool case runs under dash
C=$(card nounzip); SH_BIN=$(command -v dash) run "$P_NOUNZIP" "$B/private/repos/kida7/apk-store" good-token "$C"; rc=$?
[ $rc != 0 ] && grep -q 'unzip is needed' "$T/out" && [ ! -e "$C/Apps/ApkVisionStore" ] && ok "no unzip: stopped before anything" || bad "nounzip rc=$rc $(cat "$T/out")"
run "$P_CURL" "$B/private/repos/kida7/apk-store" good-token "$T/files"; grep -q 'is not a TrimUI card' "$T/out" && ok "a folder without Apps/: refused" || bad "not a card $(cat "$T/out")"

if [ -n "$PW" ]; then
    n=$("$PW" -NoProfile -Command "\$t=\$null;\$e=\$null;[void][System.Management.Automation.Language.Parser]::ParseFile('$R/install.ps1',[ref]\$t,[ref]\$e);\$e.Count")
    [ "$n" = 0 ] && ok "install.ps1: parse 0 errors" || bad "install.ps1 parse errors: $n"
    psrun() { env -i PATH=/usr/bin:/bin HOME="$T" APKS_API="$1" APKS_WEB="${WEB:-$B/web/public}" ${2:+GH_TOKEN=$2} KEELSON_CARD="$3" "$PW" -NoProfile -NoLogo -Command "Get-Content -Raw '$R/install.ps1' | Invoke-Expression" >"$T/out" 2>&1; }
    C=$(card ps); mkdir -p "$C/Apps/ApkVisionStore"; echo mine > "$C/Apps/ApkVisionStore/settings.json"; psrun "$B/private/repos/kida7/apk-store" good-token "$C"; rc=$?
    [ $rc = 0 ] && same "$C" 2>/dev/null; [ "$(cat "$C/Apps/ApkVisionStore/VERSION" 2>/dev/null)" = 1.0.1 ] && [ "$(cat "$C/Apps/ApkVisionStore/settings.json")" = mine ] && ! grep -q good-token "$T/out" \
        && ok "install.ps1: private repo + token: installed, own settings kept, token not printed" || bad "ps1 private rc=$rc $(cat "$T/out")"
    C=$(card pssum); b=$(tree "$C"); psrun "$B/badsum/repos/kida7/apk-store" good-token "$C"
    [ "$b" = "$(tree "$C")" ] && grep -q 'SHA-256 mismatch' "$T/out" && ok "install.ps1: wrong SHA-256: card unchanged" || bad "ps1 badsum $(cat "$T/out")"
    C=$(card psnotok); psrun "" "" "$C"
    same "$C" && ok "install.ps1: no token: installed from the github.com release page" || bad "ps1 no token $(cat "$T/out")"
    C=$(card psdown); WEB=$B/web/nowhere psrun "" "" "$C"
    grep -q 'cannot reach GitHub' "$T/out" && ok "install.ps1: GitHub unreachable: a clear message" || bad "ps1 unreachable $(cat "$T/out")"
fi
[ $fails = 0 ] && echo "INSTALL-TEST PASS" || echo "INSTALL-TEST $fails FAILED"
exit $((fails > 0))
