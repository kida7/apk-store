#!/bin/sh
# APK Store installer for the TrimUI. POSIX sh: runs on a Mac, on Linux, and under the stock firmware's busybox ash.
#   curl -fsSL https://raw.githubusercontent.com/kida7/apk-store/master/install.sh | sh
#   ... | sh -s -- adb             # the device plugged in by USB (adb)
#   ... | sh -s -- /path/to/card   # a given SD card
# Where to install: the SD card in this computer, or the TrimUI plugged in by USB (adb); several: you choose. On the device
# itself: its own card. It downloads the latest GitHub Release (zip + .sha256), checks the SHA-256, unzips, and copies only the
# package's files into Apps/ApkVisionStore: nothing is deleted, the app's settings and downloads are kept. A tool that is
# missing is found another way; adb, when needed and missing, is Google's official platform-tools, downloaded into
# ~/.cache/keelson-install (no sudo, nothing outside that folder). Optional: a GitHub token (GH_TOKEN / GITHUB_TOKEN, else a
# signed-in `gh`) lifts GitHub's anonymous rate limit; it only goes to GitHub and is never printed.
set -u

say() { printf '%s\n' "$1" "  $2" >&2; }                       # say "<tiếng Việt>" "<English>"
die() { say "LỖI: $1" "ERROR: $2"; exit 1; }
have() { command -v "$1" >/dev/null 2>&1; }

# ================= the app (everything below the next line of '=' is the same in Keelson Store's install.sh)
NAME="APK Store"; DIR=ApkVisionStore; TMPNAME=.apkstore-install
REPO_API=${APKS_API:-https://api.github.com/repos/kida7/apk-store}   # with a token only
REPO_WEB=${APKS_WEB:-https://github.com/kida7/apk-store}             # without a token: no API call, so no API rate limit
app_arg() { return 1; }                                             # no app-specific arguments
TOKEN=${GH_TOKEN:-${GITHUB_TOKEN:-}}
if [ -z "$TOKEN" ] && have gh; then TOKEN=$(GH_HOST=github.com gh auth token 2>/dev/null || true); fi

fetch_release() {   # fetch_release WORKDIR: sets VER, ZIP (a name), ZURL and SUM (the zip's SHA-256)
    if [ -z "$TOKEN" ]; then
        # the page releases/latest redirects to releases/tag/<tag>: curl reports where it landed, else the page names the tag
        get "$REPO_WEB/releases/latest" "$1/page.html" text/html || die "không kết nối được GitHub: kiểm tra mạng rồi chạy lại" "cannot reach GitHub: check the network and run again"
        VER=$(sed -n 's#^.*/releases/tag/\(v[0-9][0-9A-Za-z._-]*\)$#\1#p' "$1/page.html.url" 2>/dev/null)
        [ -n "$VER" ] || VER=$(grep -o 'releases/tag/v[0-9][0-9A-Za-z._-]*' "$1/page.html" | head -n 1 | cut -d/ -f3)
        [ -n "$VER" ] || die "không tìm thấy bản phát hành mới nhất trên GitHub" "cannot find the latest release on GitHub"
        ZIP=apk-store-${VER#v}.zip; ZURL=$REPO_WEB/releases/download/$VER/$ZIP; SURL=$ZURL.sha256
    else
        get "$REPO_API/releases/latest" "$1/rel.json" \
            || die "không đọc được bản phát hành (token không có quyền đọc kida7/apk-store, hoặc mất mạng)" "cannot read the release (the token cannot read kida7/apk-store, or no network)"
        # the release JSON (compact or indented), one field per line: tag, then each asset's API url and its browser_download_url
        tr ',{}[' '\n\n\n\n' < "$1/rel.json" | sed 's/^[[:space:]]*//; s/[[:space:]]*$//; s/^\("[a-z_]*"\)[[:space:]]*:[[:space:]]*/\1:/' > "$1/rel.txt"
        VER=$(sed -n 's/^"tag_name":"\([^"]*\)"$/\1/p' "$1/rel.txt" | head -n 1)
        grep '^"url":"[^"]*/releases/assets/[0-9]*"$' "$1/rel.txt" | sed 's/^"url":"\(.*\)"$/\1/' > "$1/api.lst"
        grep '^"browser_download_url":"' "$1/rel.txt" | sed 's/^"browser_download_url":"\(.*\)"$/\1/' > "$1/web.lst"
        [ "$(grep -c . "$1/api.lst")" = "$(grep -c . "$1/web.lst")" ] || die "không hiểu danh sách tệp của bản phát hành" "cannot read the release's file list"
        i=$(grep -n '/apk-store-[0-9A-Za-z._-]*\.zip$' "$1/web.lst" | head -n 1 | cut -d: -f1)
        [ -n "$i" ] || die "bản phát hành $VER không có tệp apk-store-*.zip" "release $VER has no apk-store-*.zip"
        ZIP=$(sed -n "${i}p" "$1/web.lst"); ZIP=${ZIP##*/}; ZURL=$(sed -n "${i}p" "$1/api.lst")
        j=$(grep -n "/$ZIP\.sha256\$" "$1/web.lst" | head -n 1 | cut -d: -f1)
        [ -n "$j" ] || die "bản phát hành $VER không có tệp $ZIP.sha256" "release $VER has no $ZIP.sha256"
        SURL=$(sed -n "${j}p" "$1/api.lst")
    fi
    get "$SURL" "$1/sum" application/octet-stream || die "không tải được $ZIP.sha256" "cannot download $ZIP.sha256"
    SUM=$(cut -d' ' -f1 < "$1/sum" | head -n 1 | tr 'A-F' 'a-f')
}
# =================

CACHE=${XDG_CACHE_HOME:-${HOME:-/tmp}/.cache}/keelson-install
TARGET=; CARD=
for a in "$@"; do
    case $a in
        adb) TARGET=adb ;;
        -h|--help) say "Cách dùng: ... | sh -s -- [adb | thư mục thẻ]" "Usage: ... | sh -s -- [adb | card folder]"; exit 0 ;;
        -*) die "tham số lạ: $a" "unknown option: $a" ;;
        *) app_arg "$a" || { TARGET=card; CARD=$a; } ;;
    esac
done

# --- the tools: each one checked, with the fallbacks; nothing is installed system-wide
if have curl; then DL=curl; elif have wget; then DL=wget
else die "cần curl hoặc wget để tải (Linux: cài gói curl, vd. sudo apt install curl)" "curl or wget is needed to download (Linux: install the curl package, e.g. sudo apt install curl)"; fi
[ -n "${TOKEN:-}" ] && [ $DL != curl ] && TOKEN=   # wget cannot keep the token off the storage host's redirect: go without it
if have sha256sum; then SHA=sha256sum; elif have shasum; then SHA=shasum; elif have openssl; then SHA=openssl; elif have python3; then SHA=python3
elif have busybox && busybox --list 2>/dev/null | grep -qx sha256sum; then SHA=busybox
else die "cần sha256sum (hoặc shasum / openssl / python3) để kiểm tệp" "sha256sum (or shasum / openssl / python3) is needed to check the file"; fi
sha_of() {   # sha_of FILE: the lowercase SHA-256
    case $SHA in
        sha256sum) sha256sum "$1" ;; shasum) shasum -a 256 "$1" ;; openssl) openssl dgst -sha256 -r "$1" ;; busybox) busybox sha256sum "$1" ;;
        python3) python3 -c 'import hashlib,sys;print(hashlib.sha256(open(sys.argv[1],"rb").read()).hexdigest())' "$1" ;;
    esac | sed 's/^SHA2*-*256([^)]*)= //' | cut -d' ' -f1 | tr 'A-F' 'a-f'
}
UNZIPS=   # the ways to unzip that exist here, tried in this order
have unzip && UNZIPS="$UNZIPS unzip"; have bsdtar && UNZIPS="$UNZIPS bsdtar"; have tar && tar --version 2>&1 | grep -qi bsdtar && UNZIPS="$UNZIPS tar"; have python3 && UNZIPS="$UNZIPS python3"
have busybox && busybox --list 2>/dev/null | grep -qx unzip && UNZIPS="$UNZIPS busybox"
[ -n "$UNZIPS" ] || die "cần unzip để giải nén (Linux: cài gói unzip, vd. sudo apt install unzip)" "unzip is needed (Linux: install the unzip package, e.g. sudo apt install unzip)"
unzip_to() {   # unzip_to ZIP DIR: the first way that works (tar only when it is bsdtar, as on a Mac: GNU / busybox tar cannot read a zip)
    for u in $UNZIPS; do
        rm -rf "$2"; mkdir -p "$2" || return 1
        case $u in
            unzip) unzip -o -q "$1" -d "$2" ;; bsdtar) bsdtar -xf "$1" -C "$2" ;; tar) tar -xf "$1" -C "$2" ;;
            python3) python3 -m zipfile -e "$1" "$2" ;; busybox) busybox unzip -o -q "$1" -d "$2" ;;
        esac >/dev/null 2>"$2.err" && return 0
    done
    return 1
}
for t in mkdir mv rm sed grep find tr cut head sort wc; do have $t || die "thiếu lệnh $t" "the command $t is missing"; done

# get URL FILE [ACCEPT]: the token (if any) goes in a curl config read from stdin, so not in the process list, and curl drops it
# when a download is redirected to another host. Writing to a card: the system's CAs first, then a CA bundle an app keeps on the
# card (the stock firmware has none).
cfg() {
    [ -n "${TOKEN:-}" ] && printf 'header = "Authorization: Bearer %s"\nheader = "X-GitHub-Api-Version: 2022-11-28"\n' "$TOKEN"
    printf 'header = "Accept: %s"\n' "${1:-*/*}"
}
get() {
    if [ $DL = curl ]; then
        CA=; [ -n "$CARD" ] && for c in "$CARD/Apps/$DIR/cacert.pem" "$CARD/Apps/KeelsonStore/cacert.pem"; do [ -f "$c" ] && { CA=$c; break; }; done
        if [ -n "$CA" ]; then
            cfg "${3:-}" | curl -fsL --retry 1 --connect-timeout 20 -K - -w '%{url_effective}' -o "$2" "$1" >"$2.url" 2>/dev/null && return 0
            cfg "${3:-}" | curl -fsSL --retry 1 --connect-timeout 20 --cacert "$CA" -K - -w '%{url_effective}' -o "$2" "$1" >"$2.url"
        else
            cfg "${3:-}" | curl -fsSL --retry 1 --connect-timeout 20 -K - -w '%{url_effective}' -o "$2" "$1" >"$2.url"
        fi
    else
        wget -q -O "$2" "$1"   # no -T: busybox 1.30 crashes on it
    fi
}

# --- adb: the system's, else the one downloaded before, else Google's official platform-tools into $CACHE
ADB=; TAB=$(printf '\t')
find_adb() {
    if have adb; then ADB=$(command -v adb); elif [ -x "$CACHE/platform-tools/adb" ]; then ADB=$CACHE/platform-tools/adb; else return 1; fi
}
get_adb() {
    find_adb && return 0
    case $(uname -s) in
        Darwin) pt=darwin ;;
        Linux) case $(uname -m) in
                   x86_64|amd64) pt=linux ;;
                   *) die "Google chỉ có adb cho Linux x86_64. Cài adb của hệ thống rồi chạy lại: Debian/Ubuntu: sudo apt install adb — Fedora: sudo dnf install android-tools — Arch: sudo pacman -S android-tools. Hoặc dùng cách cắm thẻ nhớ vào máy tính." \
                          "Google ships adb for Linux x86_64 only. Install your system's adb and run again: Debian/Ubuntu: sudo apt install adb — Fedora: sudo dnf install android-tools — Arch: sudo pacman -S android-tools. Or put the SD card in this computer instead." ;;
               esac ;;
        *) die "không tự tải được adb cho hệ điều hành này: dùng cách cắm thẻ nhớ vào máy tính" "cannot download adb for this system: put the SD card in this computer instead" ;;
    esac
    url=${KEELSON_PT_URL:-https://dl.google.com/android/repository/platform-tools-latest-$pt.zip}
    mkdir -p "$CACHE" || die "không tạo được thư mục $CACHE" "cannot create the folder $CACHE"
    say "Chưa có adb: tải Android platform-tools chính thức của Google ..." "adb is missing: downloading Google's official Android platform-tools ..."
    get "$url" "$CACHE/pt.zip.$$" || { rm -f "$CACHE/pt.zip.$$"*; die "không tải được $url" "cannot download $url"; }
    unzip_to "$CACHE/pt.zip.$$" "$CACHE/pt.new.$$" && [ -f "$CACHE/pt.new.$$/platform-tools/adb" ] \
        || { rm -rf "$CACHE/pt.zip.$$"* "$CACHE/pt.new.$$"*; die "tệp platform-tools tải về không dùng được" "the downloaded platform-tools cannot be used"; }
    chmod +x "$CACHE/pt.new.$$/platform-tools/adb"; rm -rf "$CACHE/platform-tools"
    mv "$CACHE/pt.new.$$/platform-tools" "$CACHE/platform-tools"; rm -rf "$CACHE/pt.zip.$$"* "$CACHE/pt.new.$$"*
    ADB=$CACHE/platform-tools/adb
    "$ADB" version >/dev/null 2>&1 || die "adb vừa tải không chạy được trên máy này: dùng cách cắm thẻ nhớ" "the downloaded adb does not run here: put the SD card in this computer instead"
    say "Đã tải adb: từ $url — để ở $CACHE/platform-tools (dùng lại lần sau; xoá thư mục đó nếu không cần nữa)." \
        "Downloaded adb: from $url — kept in $CACHE/platform-tools (used again next time; delete that folder when no longer needed)."
}
adb_devices() {   # one line per device: SERIAL|STATE
    "$ADB" start-server </dev/null >/dev/null 2>&1
    "$ADB" devices </dev/null 2>/dev/null | tr -d '\r' | sed -n "s/^\([^$TAB]*\)$TAB\(.*\)\$/\1|\2/p"
}
adb_help() {   # adb_help SERIAL STATE: why that device cannot be used, and what to do
    case $2 in
        unauthorized) say "Máy $1 chưa cho phép máy tính này (unauthorized): rút cáp USB rồi cắm lại; nếu màn hình máy hỏi cho phép, chọn đồng ý; rồi chạy lại lệnh. Không được thì dùng cách cắm thẻ nhớ." \
                          "Device $1 has not allowed this computer (unauthorized): unplug the USB cable and plug it in again; if the device's screen asks, allow it; then run again. Otherwise put the SD card in this computer." ;;
        offline) say "Máy $1 đang offline: rút cáp cắm lại (dùng cáp truyền dữ liệu, không phải cáp chỉ sạc; thử cổng USB khác), đợi máy khởi động xong rồi chạy lại." \
                     "Device $1 is offline: unplug and plug the cable again (a data cable, not a charge-only one; try another USB port), wait until the device has started, then run again." ;;
        no\ permissions*) say "Linux chưa cho phép dùng thiết bị USB $1 (no permissions): cài quy tắc udev cho adb (Debian/Ubuntu: sudo apt install android-sdk-platform-tools-common), rút cáp cắm lại rồi chạy lại. Hoặc dùng cách cắm thẻ nhớ." \
                              "Linux does not allow this USB device $1 (no permissions): install adb's udev rules (Debian/Ubuntu: sudo apt install android-sdk-platform-tools-common), plug the cable again and run again. Or put the SD card in this computer." ;;
        *) say "Máy $1 đang ở trạng thái '$2', chưa dùng được: khởi động máy bình thường rồi chạy lại." "Device $1 is '$2', not usable yet: start the device normally and run again." ;;
    esac
}

# --- where to install: a card in this computer (an Apps/ folder at its top) or a device on adb; several: ask
pick_card() {
    for d in ${KEELSON_MOUNTS:-/Volumes/* /media/*/* /media/* /run/media/*/* /mnt/*}; do   # KEELSON_MOUNTS: tests only
        [ -d "$d/Apps" ] && [ "$d" != / ] && printf '%s\n' "$d"
    done 2>/dev/null | sort -u
}
choose() {   # choose LIST (lines "card|PATH" / "adb|SERIAL"): sets TARGET + CARD or SERIAL; asks when there are several
    n=$(printf '%s\n' "$1" | grep -c .)
    if [ "$n" -gt 1 ]; then
        say "Thấy nhiều nơi có thể cài, chọn một:" "Several places to install to, choose one:"
        printf '%s\n' "$1" | grep . | sed 's/^card|/thẻ nhớ \/ SD card: /; s/^adb|/máy TrimUI qua USB \/ TrimUI on USB (adb): /' | sed '=' | sed 'N; s/\n/) /; s/^/  /' >&2
        ( exec 3</dev/tty ) 2>/dev/null || die "không hỏi được (không có terminal): ghi 'adb' hoặc đường dẫn thẻ làm tham số" "cannot ask (no terminal): give 'adb' or the card path as an argument"
        printf '? ' >&2; read -r k </dev/tty || k=
        case $k in ''|*[!0-9]*) die "chưa chọn" "nothing chosen" ;; esac
        [ "$k" -ge 1 ] && [ "$k" -le "$n" ] || die "số không hợp lệ: $k" "invalid number: $k"
    else k=1; fi
    c=$(printf '%s\n' "$1" | grep . | sed -n "${k}p")
    TARGET=${c%%|*}; if [ "$TARGET" = card ]; then CARD=${c#*|}; else SERIAL=${c#*|}; fi
}
scan_devices() {   # GOOD: the usable devices as "adb|SERIAL"; BAD: the others as "SERIAL|STATE"
    DEVS=$(adb_devices)
    GOOD=$(printf '%s\n' "$DEVS" | grep '|device$' | sed 's/^\(.*\)|device$/adb|\1/')
    BAD=$(printf '%s\n' "$DEVS" | grep . | grep -v '|device$')
}
bad_help() { [ -n "$BAD" ] && printf '%s\n' "$BAD" | while IFS='|' read -r s st; do adb_help "$s" "$st"; done; }
SERIAL=
if [ "$TARGET" = adb ]; then
    get_adb; scan_devices; L=$GOOD
    if [ -z "$L" ]; then
        [ -n "$BAD" ] && { bad_help; exit 1; }
        die "không thấy máy TrimUI nào nối USB: bật máy, nối bằng cáp truyền dữ liệu rồi chạy lại; không được thì dùng cách cắm thẻ nhớ" \
            "no TrimUI found on USB: turn the device on, plug it in with a data cable and run again; otherwise put the SD card in this computer"
    fi
    choose "$L"
elif [ -z "$TARGET" ]; then
    if [ -d /mnt/SDCARD/Apps ]; then TARGET=card; CARD=/mnt/SDCARD   # on the device itself
    else
        L=$(pick_card | sed 's/^/card|/'); BAD=
        if find_adb || [ -z "$L" ]; then get_adb; scan_devices; L=$(printf '%s\n%s\n' "$L" "$GOOD" | grep .); fi
        if [ -z "$L" ]; then
            bad_help
            die "không thấy thẻ TrimUI (thư mục có Apps/) hay máy TrimUI nối USB. Cắm thẻ hoặc nối máy rồi chạy lại, hoặc ghi đường dẫn thẻ: ... | sh -s -- /đường/dẫn/thẻ" \
                "no TrimUI card (a folder with Apps/) and no TrimUI on USB found. Plug one in and run again, or give the card path: ... | sh -s -- /path/to/card"
        fi
        bad_help
        choose "$L"
    fi
fi

# --- a work folder: on the card (same file system: the last step only renames) or, for adb, in $CACHE on this computer
if [ "$TARGET" = card ]; then
    CARD=${CARD%/}
    [ -d "$CARD/Apps" ] || die "$CARD không phải thẻ TrimUI (không có thư mục Apps/)" "$CARD is not a TrimUI card (no Apps/ folder)"
    say "Cài $NAME vào thẻ: $CARD" "Installing $NAME on the card: $CARD"
    WORK=$CARD/$TMPNAME.$$
    mkdir "$WORK" 2>/dev/null || die "không ghi được vào thẻ $CARD (thẻ khoá ghi / chỉ đọc?)" "cannot write to the card $CARD (write-protected / read-only?)"
else
    A() { "$ADB" -s "$SERIAL" "$@" </dev/null; }
    ash() { A shell "$1" 2>/dev/null | tr -d '\r'; }
    say "Cài $NAME vào máy TrimUI qua USB (adb: $SERIAL)" "Installing $NAME on the TrimUI over USB (adb: $SERIAL)"
    [ "$(ash 'test -d /mnt/SDCARD/Apps && echo ok')" = ok ] \
        || die "máy $SERIAL không có /mnt/SDCARD/Apps (chưa lắp thẻ nhớ, hoặc không phải máy TrimUI): không ghi gì" "device $SERIAL has no /mnt/SDCARD/Apps (no SD card, or not a TrimUI): nothing written"
    mkdir -p "$CACHE" && WORK=$CACHE/work.$$ && mkdir "$WORK" || die "không tạo được thư mục tạm trong $CACHE" "cannot create a work folder in $CACHE"
fi
trap 'rm -rf "$WORK"' EXIT
trap 'exit 1' INT TERM HUP

fetch_release "$WORK"
printf '%s' "$SUM" | grep -qx '[0-9a-f]\{64\}' || die "không có mã SHA-256 hợp lệ cho bản tải" "no valid SHA-256 for the download"
say "Tải $NAME $VER ..." "Downloading $NAME $VER ..."
get "$ZURL" "$WORK/pkg.zip" application/octet-stream || die "tải thất bại (mạng hoặc thẻ đầy); không có gì bị đổi" "download failed (network or card full); nothing was changed"
GOT=$(sha_of "$WORK/pkg.zip")
[ "$GOT" = "$SUM" ] || die "SHA-256 không khớp (có $GOT, cần $SUM): dừng, không có gì bị đổi" "SHA-256 mismatch (got $GOT, want $SUM): stopped, nothing was changed"
say "SHA-256 khớp: $SUM" "SHA-256 OK: $SUM"
unzip_to "$WORK/pkg.zip" "$WORK/x" \
    || die "giải nén thất bại (đầy chỗ?): $(head -c 200 "$WORK/x.err" 2>/dev/null); không có gì bị đổi" "unzip failed (no space left?): $(head -c 200 "$WORK/x.err" 2>/dev/null); nothing was changed"
SRC=$WORK/x/Apps/$DIR
[ -f "$SRC/launch.sh" ] && [ -f "$SRC/config.json" ] || die "gói không có Apps/$DIR đầy đủ" "the package has no complete Apps/$DIR"
(cd "$SRC" && find . -type f) | sed 's#^\./##' > "$WORK/files"; (cd "$SRC" && find . -type d) | sed 's#^\./##; s#^\.$##' | grep . > "$WORK/dirs"
NEXT_VI="mở menu Apps → \"$NAME\" (chưa thấy thì ra menu chính rồi vào lại)."; NEXT_EN="open the Apps menu → \"$NAME\" (not there yet: go back to the main menu and enter again)."

if [ "$TARGET" = card ]; then   # rename each file of the package into place: no other file is touched or deleted
    DST=$CARD/Apps/$DIR
    (mkdir -p "$DST" && while IFS= read -r d; do mkdir -p "$DST/$d" || exit 1; done < "$WORK/dirs") || die "không tạo được thư mục trong $DST" "cannot create folders in $DST"
    (while IFS= read -r f; do mv -f "$SRC/$f" "$DST/$f" || exit 1; done < "$WORK/files") \
        || die "không ghi được tệp vào $DST — chạy lại lệnh để hoàn tất" "cannot write files into $DST — run the command again to finish"
    have sync && sync
    say "Xong: $NAME $VER đã cài vào $DST." "Done: $NAME $VER installed in $DST."
    if [ "$CARD" = /mnt/SDCARD ]; then say "Bước tiếp: $NEXT_VI" "Next: $NEXT_EN"
    else say "Bước tiếp: tháo thẻ an toàn, lắp vào máy, mở menu Apps → \"$NAME\"." "Next: eject the card safely, put it in the device, open the Apps menu → \"$NAME\"."; fi
    exit 0
fi

# --- adb: push each file of the package (nothing on the device is deleted), sync, then check every file on the device
REM=/mnt/SDCARD/Apps/$DIR
grep -q "'" "$WORK/files" "$WORK/dirs" && die "gói có tên tệp lạ" "the package has an odd file name"
[ "$(ash "mkdir -p '$REM' && echo ok")" = ok ] || die "không tạo được $REM trên máy (thẻ khoá ghi?)" "cannot create $REM on the device (card write-protected?)"
(while IFS= read -r d; do [ "$(ash "mkdir -p '$REM/$d' && echo ok")" = ok ] || exit 1; done < "$WORK/dirs") \
    || die "không tạo được thư mục trong $REM trên máy" "cannot create folders in $REM on the device"
(while IFS= read -r f; do A push "$SRC/$f" "$REM/$f" >/dev/null 2>"$WORK/push.err" || exit 1; done < "$WORK/files") \
    || die "không chép được tệp vào máy ($(head -c 200 "$WORK/push.err")): kiểm tra cáp rồi chạy lại lệnh để hoàn tất" "cannot copy a file to the device ($(head -c 200 "$WORK/push.err")): check the cable and run the command again to finish"
ash sync >/dev/null
how=sha256; bad=; n=0
while IFS= read -r f; do
    r=$(ash "sha256sum '$REM/$f' 2>/dev/null" | cut -d' ' -f1)
    if [ -n "$r" ]; then [ "$r" = "$(sha_of "$SRC/$f")" ] || bad="$bad $f"
    else how=size; [ "$(ash "wc -c < '$REM/$f'" | tr -d ' ')" = "$(wc -c < "$SRC/$f" | tr -d ' ')" ] || bad="$bad $f"; fi
    n=$((n + 1))
done < "$WORK/files"
[ -z "$bad" ] || die "tệp trên máy không khớp:$bad — chạy lại lệnh" "files on the device do not match:$bad — run the command again"
say "Đã kiểm $n tệp trên máy ($how): khớp." "Checked $n files on the device ($how): all match."
say "Xong: $NAME $VER đã cài vào máy ($REM)." "Done: $NAME $VER installed on the device ($REM)."
say "Bước tiếp: trên máy, $NEXT_VI" "Next: on the device, $NEXT_EN"
