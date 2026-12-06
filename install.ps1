# APK Store installer for a TrimUI SD card on Windows. PowerShell 5.1 or later.
#   irm https://raw.githubusercontent.com/kida7/apk-store/master/install.ps1 | iex
#   a given card: $env:KEELSON_CARD='E:\'; ... | iex
# Takes the latest GitHub Release of kida7/apk-store (apk-store-<v>.zip + .sha256), checks the SHA-256, unzips into a temporary
# folder ON THE CARD, then moves the app's files into Apps\ApkVisionStore. Only the files of the zip are replaced: nothing is
# deleted, the app's settings and downloads are kept. Optional: a GitHub token ($env:GH_TOKEN / GITHUB_TOKEN, else a signed-in
# gh) lifts GitHub's anonymous rate limit; it only goes to GitHub and is never printed.
& {
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
try { [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12 } catch {}

function Say($vi, $en) { Write-Host $vi; Write-Host "  $en" }
function Fail($vi, $en) { Write-Host "LỖI: $vi" -ForegroundColor Red; Write-Host "  ERROR: $en" -ForegroundColor Red; throw 'install stopped' }

$api = if ($env:APKS_API) { $env:APKS_API } else { 'https://api.github.com/repos/kida7/apk-store' }   # with a token only
$web = if ($env:APKS_WEB) { $env:APKS_WEB } else { 'https://github.com/kida7/apk-store' }             # without a token: no API rate limit
$dir = 'ApkVisionStore'; $name = 'APK Store'
$token = if ($env:GH_TOKEN) { $env:GH_TOKEN } elseif ($env:GITHUB_TOKEN) { $env:GITHUB_TOKEN } else { $null }
if (-not $token -and (Get-Command gh -ErrorAction SilentlyContinue)) {
    $env:GH_HOST = 'github.com'; try { $token = (& gh auth token 2>$null | Select-Object -First 1) } catch { $token = $null }
}
function Hdr($accept) {
    $h = @{ 'Accept' = $accept; 'X-GitHub-Api-Version' = '2022-11-28'; 'User-Agent' = 'apk-store-install' }
    if ($token) { $h['Authorization'] = "Bearer $token" }   # Invoke-WebRequest drops it when GitHub redirects to its storage host
    $h
}

# --- the card
$card = $env:KEELSON_CARD
if (-not $card) {
    $cands = @(Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=2' -ErrorAction SilentlyContinue |
        ForEach-Object { $_.DeviceID + '\' } | Where-Object { Test-Path -LiteralPath (Join-Path $_ 'Apps') -PathType Container })
    if ($cands.Count -eq 0) {
        Fail 'không thấy thẻ TrimUI (ổ rời có thư mục Apps). Cắm thẻ rồi chạy lại, hoặc đặt $env:KEELSON_CARD=''E:\''' `
             'no TrimUI card found (a removable drive with an Apps folder). Plug it in and run again, or set $env:KEELSON_CARD=''E:\'''
    } elseif ($cands.Count -eq 1) { $card = $cands[0] }
    else {
        Say 'Thấy nhiều thẻ, chọn một:' 'Several cards found, choose one:'
        for ($i = 0; $i -lt $cands.Count; $i++) { Write-Host ("  {0}) {1}" -f ($i + 1), $cands[$i]) }
        $k = Read-Host '?'
        if ($k -notmatch '^\d+$' -or [int]$k -lt 1 -or [int]$k -gt $cands.Count) { Fail "số không hợp lệ: $k" "invalid number: $k" }
        $card = $cands[[int]$k - 1]
    }
}
if (-not (Test-Path -LiteralPath (Join-Path $card 'Apps') -PathType Container)) {
    Fail "$card không phải thẻ TrimUI (không có thư mục Apps)" "$card is not a TrimUI card (no Apps folder)"
}
Say "Thẻ: $card — cài $name" "Card: $card — installing $name"

$tmp = Join-Path $card (".apkstore-install." + [guid]::NewGuid().ToString('N').Substring(0, 8))
try { New-Item -ItemType Directory -Path $tmp | Out-Null }
catch { Fail "không ghi được vào thẻ $card (thẻ khoá ghi?)" "cannot write to the card $card (write-protected?)" }
try {
    if (-not $token) {
        # the page releases/latest redirects to releases/tag/<tag>: where it landed, else the page names the tag
        try { $r = Invoke-WebRequest -Uri "$web/releases/latest" -UseBasicParsing -TimeoutSec 60 }
        catch { Fail 'không kết nối được GitHub: kiểm tra mạng rồi chạy lại' 'cannot reach GitHub: check the network and run again' }
        $landed = if ($r.BaseResponse.ResponseUri) { "$($r.BaseResponse.ResponseUri)" } elseif ($r.BaseResponse.RequestMessage) { "$($r.BaseResponse.RequestMessage.RequestUri)" } else { '' }
        $tag = $null
        if ($landed -match '/releases/tag/(v[0-9][0-9A-Za-z._-]*)$') { $tag = $Matches[1] }
        elseif ("$($r.Content)" -match 'releases/tag/(v[0-9][0-9A-Za-z._-]*)') { $tag = $Matches[1] }
        if (-not $tag) { Fail 'không tìm thấy bản phát hành mới nhất trên GitHub' 'cannot find the latest release on GitHub' }
        $zipName = 'apk-store-' + $tag.Substring(1) + '.zip'
        $zipU = "$web/releases/download/$tag/$zipName"; $sumU = "$zipU.sha256"
    } else {
        try { $rel = Invoke-RestMethod -Uri "$api/releases/latest" -Headers (Hdr 'application/vnd.github+json') -UseBasicParsing -TimeoutSec 60 }
        catch {
            Fail 'không đọc được bản phát hành (token không có quyền đọc kida7/apk-store, hoặc mất mạng)' 'cannot read the release (the token cannot read kida7/apk-store, or no network)'
        }
        $tag = "$($rel.tag_name)"
        $zipA = @($rel.assets | Where-Object { $_.name -match '^apk-store-[0-9A-Za-z._-]+\.zip$' })[0]
        if (-not $zipA) { Fail "bản phát hành $tag không có tệp apk-store-*.zip" "release $tag has no apk-store-*.zip" }
        $zipName = $zipA.name
        $sumA = @($rel.assets | Where-Object { $_.name -eq ($zipA.name + '.sha256') })[0]
        if (-not $sumA) { Fail "bản phát hành $tag không có tệp $zipName.sha256" "release $tag has no $zipName.sha256" }
        $zipU = $zipA.url; $sumU = $sumA.url
    }
    Say "Tải $name $tag ($zipName) ..." "Downloading $name $tag ($zipName) ..."
    $sumF = Join-Path $tmp 'sum'; $zip = Join-Path $tmp 'pkg.zip'
    try { Invoke-WebRequest -Uri $sumU -OutFile $sumF -Headers (Hdr 'application/octet-stream') -UseBasicParsing -TimeoutSec 60 }
    catch { Fail "không tải được $zipName.sha256" "cannot download $zipName.sha256" }
    $sum = ((Get-Content -LiteralPath $sumF -Raw) -split '\s+')[0].ToLower()
    if ($sum -notmatch '^[0-9a-f]{64}$') { Fail "tệp .sha256 không có mã SHA-256 hợp lệ" "the .sha256 file holds no valid SHA-256" }
    try { Invoke-WebRequest -Uri $zipU -OutFile $zip -Headers (Hdr 'application/octet-stream') -UseBasicParsing -TimeoutSec 600 }
    catch { Fail "tải thất bại (mạng hoặc thẻ đầy); thẻ không bị đổi gì" "download failed (network or card full); nothing on the card was changed" }
    $got = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLower()
    if ($got -ne $sum) { Fail "SHA-256 không khớp (có $got, cần $sum): dừng, thẻ không bị đổi gì" "SHA-256 mismatch (got $got, want $sum): stopped, nothing on the card was changed" }
    Say "SHA-256 khớp: $sum" "SHA-256 OK: $sum"
    $x = Join-Path $tmp 'x'
    try { Expand-Archive -LiteralPath $zip -DestinationPath $x -Force }
    catch { Fail "giải nén thất bại (thẻ đầy?); thẻ không bị đổi gì" "unzip failed (card full?); nothing on the card was changed" }
    $src = Join-Path $x "Apps\$dir"
    if (-not ((Test-Path -LiteralPath (Join-Path $src 'launch.sh')) -and (Test-Path -LiteralPath (Join-Path $src 'config.json')))) {
        Fail "gói không có Apps\$dir đầy đủ" "the package has no complete Apps\$dir"
    }
    $dst = Join-Path $card "Apps\$dir"
    $srcFull = (Resolve-Path -LiteralPath $src).Path.TrimEnd('\', '/')
    try {
        Get-ChildItem -LiteralPath $srcFull -Recurse -File | ForEach-Object {
            $to = Join-Path $dst $_.FullName.Substring($srcFull.Length + 1)
            New-Item -ItemType Directory -Force -Path (Split-Path -Parent $to) | Out-Null
            Move-Item -LiteralPath $_.FullName -Destination $to -Force
        }
    } catch { Fail "không ghi được tệp vào $dst — chạy lại lệnh để hoàn tất" "cannot write files into $dst — run the command again to finish" }
    Say "Xong: $name $tag đã cài vào $dst." "Done: $name $tag installed in $dst."
    Say "Bước tiếp: tháo thẻ an toàn (Eject), lắp vào máy, mở menu Apps → `"$name`"." "Next: eject the card safely, put it in the device, open the Apps menu → `"$name`"."
} finally {
    Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
}
}
