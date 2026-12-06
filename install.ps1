# APK Store installer for the TrimUI, on Windows. PowerShell 5.1 or later (also PowerShell 7 on a Mac / Linux).
#   irm https://raw.githubusercontent.com/kida7/apk-store/master/install.ps1 | iex
#   the device plugged in by USB (adb): $env:KEELSON_TARGET='adb'; ... | iex
#   a given SD card:                    $env:KEELSON_CARD='E:\'; ... | iex
# Where to install: the SD card in this computer, or the TrimUI plugged in by USB (adb); several: you choose. It downloads the
# latest GitHub Release (zip + .sha256), checks the SHA-256, unzips, and copies only the package's files into Apps\ApkVisionStore:
# nothing is deleted, the app's settings and downloads are kept. Only what Windows has is used (Invoke-WebRequest, Get-FileHash,
# Expand-Archive); adb, when needed and missing, is Google's official platform-tools, downloaded into
# %LOCALAPPDATA%\keelson-install (nothing outside that folder). Optional: a GitHub token ($env:GH_TOKEN / GITHUB_TOKEN, else a
# signed-in gh) lifts GitHub's anonymous rate limit; it only goes to GitHub and is never printed.
& {
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
try { [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12 } catch {}
function Say($vi, $en) { Write-Host $vi; Write-Host "  $en" }
function Fail($vi, $en) { Write-Host "LỖI: $vi" -ForegroundColor Red; Write-Host "  ERROR: $en" -ForegroundColor Red; throw 'install stopped' }

# ================= the app (everything below the next line of '=' is the same in Keelson Store's install.ps1)
$name = 'APK Store'; $dir = 'ApkVisionStore'; $tmpName = '.apkstore-install'
$api = if ($env:APKS_API) { $env:APKS_API } else { 'https://api.github.com/repos/kida7/apk-store' }   # with a token only
$web = if ($env:APKS_WEB) { $env:APKS_WEB } else { 'https://github.com/kida7/apk-store' }             # without a token: no API rate limit
$token = if ($env:GH_TOKEN) { $env:GH_TOKEN } elseif ($env:GITHUB_TOKEN) { $env:GITHUB_TOKEN } else { $null }
if (-not $token -and (Get-Command gh -ErrorAction SilentlyContinue)) {
    $env:GH_HOST = 'github.com'; try { $token = (& gh auth token 2>$null | Select-Object -First 1) } catch { $token = $null }
}
function Hdr($accept) {
    $h = @{ 'Accept' = $accept; 'User-Agent' = 'keelson-install' }
    if ($token) { $h['Authorization'] = "Bearer $token"; $h['X-GitHub-Api-Version'] = '2022-11-28' }   # dropped on a redirect to another host
    $h
}
function Get-Release($work) {   # @{ ver; zip; url; sum }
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
        catch { Fail 'không đọc được bản phát hành (token không có quyền đọc kida7/apk-store, hoặc mất mạng)' 'cannot read the release (the token cannot read kida7/apk-store, or no network)' }
        $tag = "$($rel.tag_name)"
        $zipA = @($rel.assets | Where-Object { $_.name -match '^apk-store-[0-9A-Za-z._-]+\.zip$' })[0]
        if (-not $zipA) { Fail "bản phát hành $tag không có tệp apk-store-*.zip" "release $tag has no apk-store-*.zip" }
        $zipName = $zipA.name
        $sumA = @($rel.assets | Where-Object { $_.name -eq ($zipName + '.sha256') })[0]
        if (-not $sumA) { Fail "bản phát hành $tag không có tệp $zipName.sha256" "release $tag has no $zipName.sha256" }
        $zipU = $zipA.url; $sumU = $sumA.url
    }
    $sumF = Join-Path $work 'sum'
    try { Invoke-WebRequest -Uri $sumU -OutFile $sumF -Headers (Hdr 'application/octet-stream') -UseBasicParsing -TimeoutSec 60 }
    catch { Fail "không tải được $zipName.sha256" "cannot download $zipName.sha256" }
    @{ ver = $tag; zip = $zipName; url = $zipU; sum = ((Get-Content -LiteralPath $sumF -Raw) -split '\s+')[0].ToLower() }
}
# =================

$onWindows = ($PSVersionTable.PSEdition -eq 'Desktop') -or $IsWindows
$cache = if ($env:LOCALAPPDATA) { Join-Path $env:LOCALAPPDATA 'keelson-install' }
         elseif ($env:XDG_CACHE_HOME) { Join-Path $env:XDG_CACHE_HOME 'keelson-install' } else { Join-Path $HOME '.cache/keelson-install' }
$exe = if ($onWindows) { 'adb.exe' } else { 'adb' }
$script:adb = $null

function Find-Adb {
    $c = Get-Command adb -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($c) { $script:adb = $c.Source; return $true }
    $p = Join-Path $cache "platform-tools/$exe"
    if (Test-Path -LiteralPath $p) { $script:adb = $p; return $true }
    $false
}
function Get-Adb {   # the system's adb, else the one downloaded before, else Google's official platform-tools into $cache
    if (Find-Adb) { return }
    if ($onWindows) { $os = 'windows' }
    elseif ($IsMacOS) { $os = 'darwin' }
    elseif ([System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture -eq 'X64') { $os = 'linux' }
    else { Fail 'Google chỉ có adb cho Linux x86_64: cài adb của hệ thống (vd. sudo apt install adb) rồi chạy lại, hoặc dùng cách cắm thẻ nhớ' 'Google ships adb for Linux x86_64 only: install your system''s adb (e.g. sudo apt install adb) and run again, or put the SD card in this computer' }
    $url = if ($env:KEELSON_PT_URL) { $env:KEELSON_PT_URL } else { "https://dl.google.com/android/repository/platform-tools-latest-$os.zip" }
    Say 'Chưa có adb: tải Android platform-tools chính thức của Google ...' 'adb is missing: downloading Google''s official Android platform-tools ...'
    New-Item -ItemType Directory -Force -Path $cache | Out-Null
    $id = [guid]::NewGuid().ToString('N').Substring(0, 8); $z = Join-Path $cache "pt.$id.zip"; $x = Join-Path $cache "pt.$id"
    try {
        try { Invoke-WebRequest -Uri $url -OutFile $z -UseBasicParsing -TimeoutSec 600 } catch { Fail "không tải được $url" "cannot download $url" }
        try { Expand-Archive -LiteralPath $z -DestinationPath $x -Force } catch { Fail 'tệp platform-tools tải về không dùng được' 'the downloaded platform-tools cannot be used' }
        if (-not (Test-Path -LiteralPath (Join-Path $x "platform-tools/$exe"))) { Fail 'tệp platform-tools tải về không dùng được' 'the downloaded platform-tools cannot be used' }
        $dest = Join-Path $cache 'platform-tools'
        if (Test-Path -LiteralPath $dest) { Remove-Item -LiteralPath $dest -Recurse -Force }
        Move-Item -LiteralPath (Join-Path $x 'platform-tools') -Destination $dest
    } finally { Remove-Item -LiteralPath $z, $x -Recurse -Force -ErrorAction SilentlyContinue }
    $script:adb = Join-Path $cache "platform-tools/$exe"
    if (-not $onWindows) { & chmod +x $script:adb }
    $v = Invoke-Adb version
    if ($v.code -ne 0) { Fail 'adb vừa tải không chạy được trên máy này: dùng cách cắm thẻ nhớ' 'the downloaded adb does not run here: put the SD card in this computer instead' }
    Say "Đã tải adb: từ $url — để ở $dest (dùng lại lần sau; xoá thư mục đó nếu không cần nữa)." "Downloaded adb: from $url — kept in $dest (used again next time; delete that folder when no longer needed)."
}
function Invoke-Adb {   # @{ code; out (lines, no CR); err }: a native command, its stderr never stops the script
    $ErrorActionPreference = 'Continue'
    $all = & $script:adb @args 2>&1
    $code = $LASTEXITCODE
    $out = @($all | Where-Object { $_ -isnot [System.Management.Automation.ErrorRecord] } | ForEach-Object { "$_".TrimEnd("`r") })
    $err = (@($all | Where-Object { $_ -is [System.Management.Automation.ErrorRecord] } | ForEach-Object { "$_" }) -join ' ')
    @{ code = $code; out = $out; err = $err }
}
function Get-Devices {   # @( @{ serial; state } )
    Invoke-Adb start-server | Out-Null
    @((Invoke-Adb devices).out | Where-Object { $_ -match "^([^\t]+)\t(.+)$" } | ForEach-Object { @{ serial = $Matches[1]; state = $Matches[2] } })
}
function Show-AdbHelp($s, $st) {
    switch -Wildcard ($st) {
        'unauthorized' { Say "Máy $s chưa cho phép máy tính này (unauthorized): rút cáp USB rồi cắm lại; nếu màn hình máy hỏi cho phép, chọn đồng ý; rồi chạy lại lệnh. Không được thì dùng cách cắm thẻ nhớ." "Device $s has not allowed this computer (unauthorized): unplug the USB cable and plug it in again; if the device's screen asks, allow it; then run again. Otherwise put the SD card in this computer." }
        'offline' { Say "Máy $s đang offline: rút cáp cắm lại (dùng cáp truyền dữ liệu, không phải cáp chỉ sạc; thử cổng USB khác), đợi máy khởi động xong rồi chạy lại." "Device $s is offline: unplug and plug the cable again (a data cable, not a charge-only one; try another USB port), wait until the device has started, then run again." }
        'no permissions*' { Say "Linux chưa cho phép dùng thiết bị USB $s (no permissions): cài quy tắc udev cho adb rồi cắm lại, hoặc dùng cách cắm thẻ nhớ." "Linux does not allow this USB device $s (no permissions): install adb's udev rules and plug it in again, or put the SD card in this computer." }
        default { Say "Máy $s đang ở trạng thái '$st', chưa dùng được: khởi động máy bình thường rồi chạy lại." "Device $s is '$st', not usable yet: start the device normally and run again." }
    }
}
function Find-Cards {
    if ($onWindows) {
        @(Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=2' -ErrorAction SilentlyContinue | ForEach-Object { $_.DeviceID + '\' } |
            Where-Object { Test-Path -LiteralPath (Join-Path $_ 'Apps') -PathType Container })
    } elseif ($env:KEELSON_MOUNTS) {   # tests only
        @(Get-ChildItem -Path $env:KEELSON_MOUNTS -Directory -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName } |
            Where-Object { Test-Path -LiteralPath (Join-Path $_ 'Apps') -PathType Container })
    } else { @() }
}

# --- where to install: a card in this computer or a device on adb; several: ask
$target = $null; $card = $null; $serial = $null; $cands = @(); $bad = @()
if ($env:KEELSON_CARD) { $target = 'card'; $card = $env:KEELSON_CARD }
elseif ($env:KEELSON_TARGET -eq 'adb') {
    Get-Adb; $d = Get-Devices
    $cands = @($d | Where-Object { $_.state -eq 'device' } | ForEach-Object { @{ kind = 'adb'; v = $_.serial } }); $bad = @($d | Where-Object { $_.state -ne 'device' })
    if ($cands.Count -eq 0) {
        foreach ($b in $bad) { Show-AdbHelp $b.serial $b.state }
        if ($bad.Count -eq 0) { Fail 'không thấy máy TrimUI nào nối USB: bật máy, nối bằng cáp truyền dữ liệu rồi chạy lại (Windows có thể cần driver ADB); không được thì dùng cách cắm thẻ nhớ' 'no TrimUI found on USB: turn the device on, plug it in with a data cable and run again (Windows may need an ADB driver); otherwise put the SD card in this computer' }
        throw 'install stopped'
    }
} else {
    $cands = @(Find-Cards | ForEach-Object { @{ kind = 'card'; v = $_ } })
    if ((Find-Adb) -or $cands.Count -eq 0) {
        Get-Adb; $d = Get-Devices
        $cands += @($d | Where-Object { $_.state -eq 'device' } | ForEach-Object { @{ kind = 'adb'; v = $_.serial } }); $bad = @($d | Where-Object { $_.state -ne 'device' })
    }
    foreach ($b in $bad) { Show-AdbHelp $b.serial $b.state }
    if ($cands.Count -eq 0) {
        Fail 'không thấy thẻ TrimUI (ổ rời có thư mục Apps) hay máy TrimUI nối USB. Cắm thẻ hoặc nối máy rồi chạy lại, hoặc đặt $env:KEELSON_CARD=''E:\''' `
             'no TrimUI card (a removable drive with an Apps folder) and no TrimUI on USB found. Plug one in and run again, or set $env:KEELSON_CARD=''E:\'''
    }
}
if (-not $target) {
    $k = 1
    if ($cands.Count -gt 1) {
        Say 'Thấy nhiều nơi có thể cài, chọn một:' 'Several places to install to, choose one:'
        for ($i = 0; $i -lt $cands.Count; $i++) {
            $label = if ($cands[$i].kind -eq 'card') { "thẻ nhớ / SD card: $($cands[$i].v)" } else { "máy TrimUI qua USB / TrimUI on USB (adb): $($cands[$i].v)" }
            Write-Host ("  {0}) {1}" -f ($i + 1), $label)
        }
        try { $k = Read-Host '?' } catch { Fail 'không hỏi được: đặt $env:KEELSON_TARGET=''adb'' hoặc $env:KEELSON_CARD rồi chạy lại' 'cannot ask: set $env:KEELSON_TARGET=''adb'' or $env:KEELSON_CARD and run again' }
        if ("$k" -notmatch '^\d+$' -or [int]$k -lt 1 -or [int]$k -gt $cands.Count) { Fail "số không hợp lệ: $k" "invalid number: $k" }
    }
    $c = $cands[[int]$k - 1]; $target = $c.kind
    if ($target -eq 'card') { $card = $c.v } else { $serial = $c.v }
}

# --- a work folder: on the card (the last step only moves files) or, for adb, in $cache on this computer
function Sh($cmd) { $r = Invoke-Adb -s $serial shell $cmd; @($r.out) -join "`n" }
if ($target -eq 'card') {
    if (-not (Test-Path -LiteralPath (Join-Path $card 'Apps') -PathType Container)) { Fail "$card không phải thẻ TrimUI (không có thư mục Apps)" "$card is not a TrimUI card (no Apps folder)" }
    Say "Cài $name vào thẻ: $card" "Installing $name on the card: $card"
    $work = Join-Path $card ($tmpName + '.' + [guid]::NewGuid().ToString('N').Substring(0, 8))
    try { New-Item -ItemType Directory -Path $work | Out-Null } catch { Fail "không ghi được vào thẻ $card (thẻ khoá ghi?)" "cannot write to the card $card (write-protected?)" }
} else {
    Say "Cài $name vào máy TrimUI qua USB (adb: $serial)" "Installing $name on the TrimUI over USB (adb: $serial)"
    if ((Sh 'test -d /mnt/SDCARD/Apps && echo ok') -ne 'ok') { Fail "máy $serial không có /mnt/SDCARD/Apps (chưa lắp thẻ nhớ, hoặc không phải máy TrimUI): không ghi gì" "device $serial has no /mnt/SDCARD/Apps (no SD card, or not a TrimUI): nothing written" }
    $work = Join-Path $cache ('work.' + [guid]::NewGuid().ToString('N').Substring(0, 8))
    New-Item -ItemType Directory -Force -Path $work | Out-Null
}
try {
    $rel = Get-Release $work
    if ($rel.sum -notmatch '^[0-9a-f]{64}$') { Fail 'không có mã SHA-256 hợp lệ cho bản tải' 'no valid SHA-256 for the download' }
    Say "Tải $name $($rel.ver) ..." "Downloading $name $($rel.ver) ..."
    $zip = Join-Path $work 'pkg.zip'
    try { Invoke-WebRequest -Uri $rel.url -OutFile $zip -Headers (Hdr 'application/octet-stream') -UseBasicParsing -TimeoutSec 600 }
    catch { Fail 'tải thất bại (mạng hoặc thẻ đầy); không có gì bị đổi' 'download failed (network or card full); nothing was changed' }
    $got = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLower()
    if ($got -ne $rel.sum) { Fail "SHA-256 không khớp (có $got, cần $($rel.sum)): dừng, không có gì bị đổi" "SHA-256 mismatch (got $got, want $($rel.sum)): stopped, nothing was changed" }
    Say "SHA-256 khớp: $got" "SHA-256 OK: $got"
    $x = Join-Path $work 'x'
    try { Expand-Archive -LiteralPath $zip -DestinationPath $x -Force } catch { Fail 'giải nén thất bại (đầy chỗ?); không có gì bị đổi' 'unzip failed (no space left?); nothing was changed' }
    $src = Join-Path $x "Apps/$dir"
    if (-not ((Test-Path -LiteralPath (Join-Path $src 'launch.sh')) -and (Test-Path -LiteralPath (Join-Path $src 'config.json')))) { Fail "gói không có Apps/$dir đầy đủ" "the package has no complete Apps/$dir" }
    $srcFull = (Resolve-Path -LiteralPath $src).Path.TrimEnd('\', '/')
    $files = @(Get-ChildItem -LiteralPath $srcFull -Recurse -File | ForEach-Object { @{ full = $_.FullName; rel = $_.FullName.Substring($srcFull.Length + 1).Replace('\', '/') } })
    $next = @("mở menu Apps → `"$name`" (chưa thấy thì ra menu chính rồi vào lại).", "open the Apps menu → `"$name`" (not there yet: go back to the main menu and enter again).")

    if ($target -eq 'card') {   # move each file of the package into place: no other file is touched or deleted
        $dst = Join-Path $card "Apps/$dir"
        try {
            foreach ($f in $files) {
                $to = Join-Path $dst $f.rel
                New-Item -ItemType Directory -Force -Path (Split-Path -Parent $to) | Out-Null
                Move-Item -LiteralPath $f.full -Destination $to -Force
            }
        } catch { Fail "không ghi được tệp vào $dst — chạy lại lệnh để hoàn tất" "cannot write files into $dst — run the command again to finish" }
        Say "Xong: $name $($rel.ver) đã cài vào $dst." "Done: $name $($rel.ver) installed in $dst."
        Say "Bước tiếp: tháo thẻ an toàn (Eject), lắp vào máy, mở menu Apps → `"$name`"." "Next: eject the card safely, put it in the device, open the Apps menu → `"$name`"."
        return
    }

    # --- adb: push each file of the package (nothing on the device is deleted), sync, then check every file on the device
    $rem = "/mnt/SDCARD/Apps/$dir"
    if (@($files | Where-Object { $_.rel -match "['`"]" }).Count) { Fail 'gói có tên tệp lạ' 'the package has an odd file name' }
    $dirs = @($files | ForEach-Object { $p = $_.rel; $i = $p.LastIndexOf('/'); if ($i -gt 0) { "$rem/" + $p.Substring(0, $i) } else { $rem } } | Sort-Object -Unique)
    foreach ($d in $dirs) { if ((Sh "mkdir -p '$d' && echo ok") -ne 'ok') { Fail "không tạo được $d trên máy (thẻ khoá ghi?)" "cannot create $d on the device (card write-protected?)" } }
    foreach ($f in $files) {
        $r = Invoke-Adb -s $serial push $f.full "$rem/$($f.rel)"
        if ($r.code -ne 0) { Fail "không chép được tệp vào máy ($($r.err)): kiểm tra cáp rồi chạy lại lệnh để hoàn tất" "cannot copy a file to the device ($($r.err)): check the cable and run the command again to finish" }
    }
    Sh 'sync' | Out-Null
    $how = 'sha256'; $badF = @()
    foreach ($f in $files) {
        $r = ((Sh "sha256sum '$rem/$($f.rel)' 2>/dev/null") -split '\s+')[0]
        if ($r) { if ($r -ne (Get-FileHash -LiteralPath $f.full -Algorithm SHA256).Hash.ToLower()) { $badF += $f.rel } }
        else { $how = 'size'; if ((Sh "wc -c < '$rem/$($f.rel)'").Trim() -ne "$((Get-Item -LiteralPath $f.full).Length)") { $badF += $f.rel } }
    }
    if ($badF.Count) { Fail "tệp trên máy không khớp: $($badF -join ', ') — chạy lại lệnh" "files on the device do not match: $($badF -join ', ') — run the command again" }
    Say "Đã kiểm $($files.Count) tệp trên máy ($how): khớp." "Checked $($files.Count) files on the device ($how): all match."
    Say "Xong: $name $($rel.ver) đã cài vào máy ($rem)." "Done: $name $($rel.ver) installed on the device ($rem)."
    Say "Bước tiếp: trên máy, $($next[0])" "Next: on the device, $($next[1])"
} finally {
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}
}
