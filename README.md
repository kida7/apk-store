# APK Store cho TrimUI

[Tiếng Việt](#tiếng-việt) · [English](#english)

## Tiếng Việt

APK Store là ứng dụng chạy trên máy chơi game **TrimUI Smart Pro / Smart Pro S**. Ứng dụng giúp bạn tìm và tải game, ứng dụng Android từ các trang APKVision, APKPure và APKAward thẳng về thẻ nhớ. Sau khi tải xong, bạn cài game bằng ứng dụng **APK Installer** trên máy.

### Cài đặt

1. Cắm thẻ nhớ của máy TrimUI vào máy tính.
2. Mở cửa sổ dòng lệnh:
   - **Mac / Linux**: mở **Terminal**.
   - **Windows**: bấm **Start**, gõ **PowerShell**, rồi mở nó.
3. Dán **một** lệnh dưới đây rồi bấm Enter:

   Mac / Linux:
   ```sh
   curl -fsSL https://raw.githubusercontent.com/kida7/apk-store/master/install.sh | sh
   ```
   Windows:
   ```powershell
   irm https://raw.githubusercontent.com/kida7/apk-store/master/install.ps1 | iex
   ```
   Lệnh tự tìm thẻ nhớ, tải bản mới nhất, kiểm tra tệp tải về có nguyên vẹn không, rồi chép ứng dụng vào thẻ.
4. Khi thấy chữ **Xong**, tháo thẻ an toàn (Eject) rồi lắp lại vào máy TrimUI.
5. Trên máy, mở menu **Apps → APK Store**.

**Cách khác (không dùng lệnh):** vào trang [Releases](https://github.com/kida7/apk-store/releases/latest) và tải tệp `apk-store-….zip`. Giải nén tệp vào **thư mục gốc của thẻ nhớ**. Sau khi giải nén, thẻ phải có thư mục `Apps/ApkVisionStore`. Nếu máy hỏi có ghi đè không, chọn ghi đè.

### Cập nhật

Muốn lên bản mới, bạn chạy lại đúng lệnh ở bước 3. Các game đã tải và phần cài đặt của ứng dụng vẫn được giữ nguyên.

### Cách dùng

- Chọn nguồn và mục (Trò chơi, Ứng dụng…), hoặc vào mục **Tìm kiếm** để tìm theo tên.
- Chọn một game, xem ảnh và mô tả, rồi bấm **A** để tải về.
- Tệp tải về nằm trong thư mục `Data/apk` trên thẻ nhớ. Mục **Đã tải** liệt kê các tệp bạn đã tải.
- Để cài game, bạn mở ứng dụng **APK Installer** trên máy rồi chọn tệp vừa tải. Lưu ý: không phải game Android nào cũng chạy được trên máy TrimUI.

### Gặp lỗi

- **"không thấy thẻ TrimUI"**: hãy kiểm tra thẻ đã cắm và máy tính đã nhận thẻ chưa. Thẻ phải có thư mục `Apps`. Bạn cũng có thể ghi đường dẫn tới thẻ ở cuối lệnh:
  - Mac / Linux: `… | sh -s -- /Volumes/TÊN_THẺ`
  - Windows: chạy `$env:KEELSON_CARD='E:\'` trước, rồi mới chạy lệnh cài.
- **Thấy nhiều thẻ**: lệnh sẽ liệt kê các thẻ tìm được. Bạn gõ số của thẻ muốn cài rồi bấm Enter.
- **Lỗi mạng hoặc "GitHub tạm giới hạn"**: kiểm tra Internet, đợi vài phút rồi chạy lại. Nếu chưa cài xong thì thẻ không bị thay đổi gì.
- **"không ghi được vào thẻ"**: thẻ đang bị khoá ghi (gạt khoá nhỏ ở cạnh thẻ hoặc adapter) hoặc thẻ đã đầy.

## English

APK Store is an app for the **TrimUI Smart Pro / Smart Pro S** handheld. It lets you find and download Android games and apps from APKVision, APKPure and APKAward straight to the SD card. You then install them with the **APK Installer** app on the device.

### Install

1. Put the TrimUI's SD card into your computer.
2. Open a command window:
   - **Mac / Linux**: open **Terminal**.
   - **Windows**: click **Start**, type **PowerShell**, and open it.
3. Paste **one** of these commands and press Enter:

   Mac / Linux:
   ```sh
   curl -fsSL https://raw.githubusercontent.com/kida7/apk-store/master/install.sh | sh
   ```
   Windows:
   ```powershell
   irm https://raw.githubusercontent.com/kida7/apk-store/master/install.ps1 | iex
   ```
   The command finds the SD card, downloads the latest version, checks that the download is intact, and copies the app to the card.
4. When you see **Done**, eject the card safely and put it back in the TrimUI.
5. On the device, open **Apps → APK Store**.

**Other way (no command):** go to [Releases](https://github.com/kida7/apk-store/releases/latest) and download `apk-store-….zip`. Unzip it into the **top folder of the SD card**. After unzipping, the card should have a folder `Apps/ApkVisionStore`. If asked whether to overwrite, choose yes.

### Update

To get a new version, run the same command from step 3 again. Your downloaded games and the app's settings are kept.

### How to use

- Pick a source and a section (Games, Apps…), or use **Search** to look up a game by name.
- Choose a game, look at its screenshots and description, and press **A** to download it.
- Downloads are saved in the `Data/apk` folder on the SD card. The **Downloaded** tab lists the files you have downloaded.
- To install a game, open the **APK Installer** app on the device and choose the file you downloaded. Note: not every Android game runs on the TrimUI.

### Troubleshooting

- **"no TrimUI card found"**: make sure the card is plugged in and your computer shows it. The card must have an `Apps` folder. You can also give the card's path at the end of the command:
  - Mac / Linux: `… | sh -s -- /Volumes/CARD_NAME`
  - Windows: run `$env:KEELSON_CARD='E:\'` first, then run the install command.
- **Several cards found**: the command lists the cards it found. Type the number of the card you want and press Enter.
- **Network error or "GitHub is rate-limiting"**: check your Internet connection, wait a few minutes and run the command again. If the install did not finish, nothing on the card was changed.
- **"cannot write to the card"**: the card is write-protected (check the small lock switch on the card or its adapter), or the card is full.

## Dành cho người phát triển / For developers

```sh
cargo build --release --locked && make release   # out/apkvision-store.zip
bash tests/install_test.sh /path/to/busybox [/path/to/pwsh]   # installer tests
```

A tag `vX.Y.Z` (equal to the version in `Cargo.toml`) publishes `apk-store-X.Y.Z.zip` + `.sha256` as a GitHub Release.
