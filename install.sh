#!/bin/sh
# APK Store installer for a TrimUI SD card. POSIX sh: runs under the stock firmware's busybox ash, on a Mac or on Linux.
#   curl -fsSL https://raw.githubusercontent.com/kida7/apk-store/master/install.sh | sh
#   a given card: ... | sh -s -- /path/to/card
# Takes the latest GitHub Release of kida7/apk-store (apk-store-<v>.zip + apk-store-<v>.zip.sha256), checks the SHA-256,
# unzips into a temporary folder ON THE CARD, then moves the app's files into Apps/ApkVisionStore. Only the files of the zip
# are replaced: nothing is deleted, the app's settings and downloads are kept. Optional: a GitHub token (GH_TOKEN / GITHUB_TOKEN,
# else a signed-in `gh`) lifts GitHub's anonymous rate limit; it only goes to GitHub and is never printed.
set -u

REPO_API=${APKS_API:-https://api.github.com/repos/kida7/apk-store}   # with a token only
REPO_WEB=${APKS_WEB:-https://github.com/kida7/apk-store}             # without a token: no API call, so no API rate limit
DIR=ApkVisionStore; NAME="APK Store"

say() { printf '%s\n' "$1" "  $2" >&2; }                       # say "<tiếng Việt>" "<English>"
die() { say "LỖI: $1" "ERROR: $2"; [ -n "${TMPD:-}" ] && rm -rf "$TMPD"; exit 1; }
have() { command -v "$1" >/dev/null 2>&1; }

CARD=
for a in "$@"; do
    case $a in
        -h|--help) say "Cách dùng: ... | sh -s -- [thư mục thẻ]" "Usage: ... | sh -s -- [card folder]"; exit 0 ;;
        -*) die "tham số lạ: $a" "unknown option: $a" ;;
        *) CARD=$a ;;
    esac
done

# --- the tools this script uses, each checked, with a fallback where one exists
if have curl; then DL=curl; elif have wget; then DL=wget
else die "cần curl hoặc wget để tải" "curl or wget is needed to download"; fi
if have sha256sum; then SHA="sha256sum"; elif have shasum; then SHA="shasum -a 256"; elif have openssl; then SHA="openssl dgst -sha256 -r"
elif have busybox && busybox --list 2>/dev/null | grep -qx sha256sum; then SHA="busybox sha256sum"
else die "cần sha256sum (hoặc shasum/openssl) để kiểm tệp" "sha256sum (or shasum/openssl) is needed to check the file"; fi
if have unzip; then UNZIP=unzip; elif have busybox && busybox --list 2>/dev/null | grep -qx unzip; then UNZIP="busybox unzip"
else die "cần unzip để giải nén" "unzip is needed to extract the zip"; fi
for t in mkdir mv rm sed grep find tr cut head sort; do have $t || die "thiếu lệnh $t" "the command $t is missing"; done

# --- an optional GitHub token: never on a command line, never printed
TOKEN=${GH_TOKEN:-${GITHUB_TOKEN:-}}
if [ -z "$TOKEN" ] && have gh; then TOKEN=$(GH_HOST=github.com gh auth token 2>/dev/null || true); fi
[ -n "$TOKEN" ] && [ $DL != curl ] && TOKEN=   # wget cannot keep the token off the storage host's redirect: go without it

# --- the card
pick_card() {   # the folders that look like a TrimUI card (an Apps/ folder at their top)
    for d in /Volumes/* /media/*/* /media/* /run/media/*/* /mnt/*; do
        [ -d "$d/Apps" ] && [ "$d" != / ] && printf '%s\n' "$d"
    done 2>/dev/null | sort -u
}
if [ -z "$CARD" ]; then
    if [ -d /mnt/SDCARD/Apps ]; then CARD=/mnt/SDCARD
    else
        LIST=$(pick_card); N=$(printf '%s' "$LIST" | grep -c .)
        if [ "$N" = 1 ]; then CARD=$LIST
        elif [ "$N" = 0 ]; then
            die "không thấy thẻ TrimUI (thư mục có Apps/). Cắm thẻ rồi chạy lại, hoặc ghi đường dẫn: ... | sh -s -- /đường/dẫn/thẻ" \
                "no TrimUI card found (a folder with Apps/). Plug the card in and run again, or give its path: ... | sh -s -- /path/to/card"
        else
            say "Thấy nhiều thẻ, chọn một:" "Several cards found, choose one:"
            printf '%s\n' "$LIST" | while IFS= read -r d; do i=$(( ${i:-0} + 1 )); echo "  $i) $d" >&2; done
            [ -r /dev/tty ] || die "không hỏi được (không có terminal): ghi đường dẫn thẻ làm tham số" "cannot ask (no terminal): give the card path as an argument"
            printf '? ' >&2; read -r k </dev/tty || k=
            case $k in ''|*[!0-9]*) die "chưa chọn thẻ" "no card chosen" ;; esac
            CARD=$(printf '%s\n' "$LIST" | sed -n "${k}p"); [ -n "$CARD" ] || die "số không hợp lệ: $k" "invalid number: $k"
        fi
    fi
fi
CARD=${CARD%/}
[ -d "$CARD/Apps" ] || die "$CARD không phải thẻ TrimUI (không có thư mục Apps/)" "$CARD is not a TrimUI card (no Apps/ folder)"
say "Thẻ: $CARD — cài $NAME" "Card: $CARD — installing $NAME"

TMPD=$CARD/.apkstore-install.$$
mkdir "$TMPD" 2>/dev/null || { TMPD=; die "không ghi được vào thẻ $CARD (thẻ khoá ghi / chỉ đọc?)" "cannot write to the card $CARD (write-protected / read-only?)"; }
trap 'rm -rf "$TMPD"' EXIT
trap 'exit 1' INT TERM HUP

# get URL FILE [ACCEPT]: the token (if any) goes in a curl config read from stdin, so not in the process list; curl drops it when
# GitHub redirects the download to its storage host. The system's CAs first, then a CA bundle an app keeps on the card (the
# stock firmware has none).
cfg() {
    [ -n "$TOKEN" ] && printf 'header = "Authorization: Bearer %s"\n' "$TOKEN"
    printf 'header = "Accept: %s"\nheader = "X-GitHub-Api-Version: 2022-11-28"\n' "${1:-application/vnd.github+json}"
}
get() {
    if [ $DL = curl ]; then
        CA=; for c in "$CARD/Apps/$DIR/cacert.pem" "$CARD/Apps/KeelsonStore/cacert.pem"; do [ -f "$c" ] && { CA=$c; break; }; done
        if [ -n "$CA" ]; then
            cfg "${3:-}" | curl -fsL --retry 1 --connect-timeout 20 -K - -w '%{url_effective}' -o "$2" "$1" >"$2.url" 2>/dev/null && return 0
            cfg "${3:-}" | curl -fsSL --retry 1 --connect-timeout 20 --cacert "$CA" -K - -w '%{url_effective}' -o "$2" "$1" >"$2.url"
        else
            cfg "${3:-}" | curl -fsSL --retry 1 --connect-timeout 20 -K - -w '%{url_effective}' -o "$2" "$1" >"$2.url"
        fi
    else
        wget -q -O "$2" "$1"   # public repo only; no -T: busybox 1.30 crashes on it
    fi
}
if [ -z "$TOKEN" ]; then
    # the page releases/latest redirects to releases/tag/<tag>: curl reports where it landed, else the page names the tag
    get "$REPO_WEB/releases/latest" "$TMPD/page.html" text/html || die "không kết nối được GitHub: kiểm tra mạng rồi chạy lại" "cannot reach GitHub: check the network and run again"
    TAG=$(sed -n 's#^.*/releases/tag/\(v[0-9][0-9A-Za-z._-]*\)$#\1#p' "$TMPD/page.html.url" 2>/dev/null)
    [ -n "$TAG" ] || TAG=$(grep -o 'releases/tag/v[0-9][0-9A-Za-z._-]*' "$TMPD/page.html" | head -n 1 | cut -d/ -f3)
    [ -n "$TAG" ] || die "không tìm thấy bản phát hành mới nhất trên GitHub" "cannot find the latest release on GitHub"
    ZIP=apk-store-${TAG#v}.zip; ZURL=$REPO_WEB/releases/download/$TAG/$ZIP; SURL=$ZURL.sha256
else
    if ! get "$REPO_API/releases/latest" "$TMPD/rel.json"; then
        die "không đọc được bản phát hành (token không có quyền đọc kida7/apk-store, hoặc mất mạng)" \
            "cannot read the release (the token cannot read kida7/apk-store, or no network)"
    fi
    # the release JSON (compact or indented), one field per line: tag, then each asset's API url and its browser_download_url, in order
    tr ',{}[' '\n\n\n\n' < "$TMPD/rel.json" | sed 's/^[[:space:]]*//; s/[[:space:]]*$//; s/^\("[a-z_]*"\)[[:space:]]*:[[:space:]]*/\1:/' > "$TMPD/rel.txt"
    TAG=$(sed -n 's/^"tag_name":"\([^"]*\)"$/\1/p' "$TMPD/rel.txt" | head -n 1)
    grep '^"url":"[^"]*/releases/assets/[0-9]*"$' "$TMPD/rel.txt" | sed 's/^"url":"\(.*\)"$/\1/' > "$TMPD/api.lst"
    grep '^"browser_download_url":"' "$TMPD/rel.txt" | sed 's/^"browser_download_url":"\(.*\)"$/\1/' > "$TMPD/web.lst"
    [ "$(grep -c . "$TMPD/api.lst")" = "$(grep -c . "$TMPD/web.lst")" ] || die "không hiểu danh sách tệp của bản phát hành" "cannot read the release's file list"
    i=$(grep -n '/apk-store-[0-9A-Za-z._-]*\.zip$' "$TMPD/web.lst" | head -n 1 | cut -d: -f1)
    [ -n "$i" ] || die "bản phát hành $TAG không có tệp apk-store-*.zip" "release $TAG has no apk-store-*.zip"
    ZWEB=$(sed -n "${i}p" "$TMPD/web.lst"); ZAPI=$(sed -n "${i}p" "$TMPD/api.lst"); ZIP=${ZWEB##*/}
    j=$(grep -n "/$ZIP\.sha256\$" "$TMPD/web.lst" | head -n 1 | cut -d: -f1)
    [ -n "$j" ] || die "bản phát hành $TAG không có tệp $ZIP.sha256" "release $TAG has no $ZIP.sha256"
    SWEB=$(sed -n "${j}p" "$TMPD/web.lst"); SAPI=$(sed -n "${j}p" "$TMPD/api.lst")
    ZURL=$ZAPI; SURL=$SAPI
fi
say "Tải $NAME $TAG ($ZIP) ..." "Downloading $NAME $TAG ($ZIP) ..."
get "$SURL" "$TMPD/sum" application/octet-stream || die "không tải được $ZIP.sha256" "cannot download $ZIP.sha256"
SUM=$(cut -d' ' -f1 < "$TMPD/sum" | head -n 1 | tr 'A-F' 'a-f')
printf '%s' "$SUM" | grep -qx '[0-9a-f]\{64\}' || die "tệp $ZIP.sha256 không có mã SHA-256 hợp lệ" "$ZIP.sha256 holds no valid SHA-256"
get "$ZURL" "$TMPD/pkg.zip" application/octet-stream || die "tải thất bại (mạng hoặc thẻ đầy); thẻ không bị đổi gì" "download failed (network or card full); nothing on the card was changed"
GOT=$($SHA "$TMPD/pkg.zip" | sed 's/^SHA2*-*256([^)]*)= //' | cut -d' ' -f1 | tr 'A-F' 'a-f')
[ "$GOT" = "$SUM" ] || die "SHA-256 không khớp (có $GOT, cần $SUM): dừng, thẻ không bị đổi gì" "SHA-256 mismatch (got $GOT, want $SUM): stopped, nothing on the card was changed"
say "SHA-256 khớp: $SUM" "SHA-256 OK: $SUM"

mkdir "$TMPD/x" && $UNZIP -o -q "$TMPD/pkg.zip" -d "$TMPD/x" >/dev/null 2>"$TMPD/unzip.err" \
    || die "giải nén thất bại (thẻ đầy?): $(head -c 200 "$TMPD/unzip.err"); thẻ không bị đổi gì" "unzip failed (card full?): $(head -c 200 "$TMPD/unzip.err"); nothing on the card was changed"
SRC=$TMPD/x/Apps/$DIR
[ -f "$SRC/launch.sh" ] && [ -f "$SRC/config.json" ] || die "gói không có Apps/$DIR đầy đủ" "the package has no complete Apps/$DIR"

DST=$CARD/Apps/$DIR
(cd "$SRC" && find . -type d) | while IFS= read -r d; do mkdir -p "$DST/$d" || exit 1; done || die "không tạo được thư mục trong $DST" "cannot create folders in $DST"
(cd "$SRC" && find . -type f) | while IFS= read -r f; do mv -f "$SRC/$f" "$DST/$f" || exit 1; done \
    || die "không ghi được tệp vào $DST — chạy lại lệnh để hoàn tất" "cannot write files into $DST — run the command again to finish"
have sync && sync
say "Xong: $NAME $TAG đã cài vào $DST." "Done: $NAME $TAG installed in $DST."
if [ "$CARD" = /mnt/SDCARD ]; then
    say "Bước tiếp: mở menu Apps → \"$NAME\" (chưa thấy thì ra menu chính rồi vào lại)." "Next: open the Apps menu → \"$NAME\" (not there yet: go back to the main menu and enter again)."
else
    say "Bước tiếp: tháo thẻ an toàn, lắp vào máy, mở menu Apps → \"$NAME\"." "Next: eject the card safely, put it in the device, open the Apps menu → \"$NAME\"."
fi
