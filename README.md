# APK Store (ApkVisionStore) cho TrimUI

Ứng dụng tìm và tải game Android (APKPure, APKAward) ngay trên máy TrimUI Smart Pro / Smart Pro S.
*An app to find and download Android games (APKPure, APKAward) on the TrimUI Smart Pro / Smart Pro S.*

## Cài bằng một lệnh / One-line install

Cắm thẻ nhớ của máy vào máy tính rồi chạy một lệnh. Script tự tìm thẻ (thư mục có `Apps/`); nếu có nhiều thẻ, script sẽ hỏi bạn chọn thẻ nào. Script tải bản Release mới nhất, kiểm SHA-256 với tệp `.sha256` của Release, rồi giải nén vào `Apps/ApkVisionStore`. Chỉ các tệp có trong gói bị ghi đè; cài đặt và dữ liệu của ứng dụng được giữ nguyên.
*Plug the device's SD card into a computer and run one command. The script finds the card itself (a folder with `Apps/`); if there are several, it asks which one. It downloads the latest Release, checks its SHA-256 against the Release's `.sha256` file, and unzips into `Apps/ApkVisionStore`. Only the package's files are overwritten; the app's settings and data are kept.*

**Repo đang private / The repo is private (now)**: cần [GitHub CLI](https://cli.github.com) đã đăng nhập (`gh auth login`), hoặc đặt biến `GH_TOKEN`. / *needs a signed-in [GitHub CLI](https://cli.github.com) (`gh auth login`), or set `GH_TOKEN`.*

```sh
# Mac / Linux
gh api repos/kida7/apk-store/contents/install.sh -H 'Accept: application/vnd.github.raw' | sh
```
```powershell
# Windows (PowerShell)
gh api repos/kida7/apk-store/contents/install.ps1 -H 'Accept: application/vnd.github.raw' | iex
```

**Khi repo công khai / Once the repo is public** (không cần token / no token needed):

```sh
# Mac / Linux
curl -fsSL https://raw.githubusercontent.com/kida7/apk-store/master/install.sh | sh
```
```powershell
# Windows (PowerShell)
irm https://raw.githubusercontent.com/kida7/apk-store/master/install.ps1 | iex
```

Chỉ định thẻ / *A given card*: `... | sh -s -- /Volumes/SDCARD` — Windows: `$env:KEELSON_CARD='E:\'` trước lệnh / *before the command*.

Sau khi cài: tháo thẻ an toàn, lắp vào máy, mở menu **Apps → APK Store**.
*After installing: eject the card safely, put it in the device, open **Apps → APK Store**.*

Script chỉ gửi token (nếu có) tới GitHub và không in token ra. Script không gửi dữ liệu nào khác đi đâu. Nếu SHA-256 sai, script dừng lại và thẻ không bị thay đổi gì.
*The script sends the token (if any) only to GitHub and never prints it. It sends no other data anywhere. On a wrong SHA-256 it stops and nothing on the card is changed.*

Test / *Tests*: `bash tests/install_test.sh /path/to/busybox [/path/to/pwsh]`.

## Build

```sh
cargo build --release --locked && make release   # out/apkvision-store.zip
```

A tag `vX.Y.Z` (equal to the version in `Cargo.toml`) publishes `apk-store-X.Y.Z.zip` + `.sha256` as a GitHub Release.
