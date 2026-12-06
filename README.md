# APK Store cho TrimUI

[Tiếng Việt](#tiếng-việt) · [English](#english)

## Tiếng Việt

APK Store là ứng dụng chạy trên máy chơi game **TrimUI Smart Pro / Smart Pro S**. Ứng dụng giúp bạn tìm và tải game, ứng dụng Android từ các trang APKVision, APKPure và APKAward thẳng về thẻ nhớ. Sau khi tải xong, bạn cài game bằng ứng dụng **APK Installer** trên máy.

### Cài đặt

1. Cắm thẻ nhớ của máy TrimUI vào máy tính, **hoặc** bật máy TrimUI rồi nối máy vào máy tính bằng cáp USB (xem [Nối máy qua USB](#nối-máy-qua-usb)).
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
   Lệnh tự tìm thẻ nhớ hoặc máy, tải bản mới nhất, kiểm tra tệp tải về có nguyên vẹn không, rồi chép ứng dụng vào. Nếu thấy nhiều nơi (vd. vừa có thẻ vừa có máy), lệnh sẽ hỏi bạn chọn.
4. Khi thấy chữ **Xong**: nếu dùng thẻ, tháo thẻ an toàn (Eject) rồi lắp lại vào máy TrimUI.
5. Trên máy, mở menu **Apps → APK Store**.

### Nối máy qua USB

- Bật máy TrimUI, đợi vào menu chính, rồi nối với máy tính bằng **cáp USB truyền dữ liệu** (cáp chỉ để sạc sẽ không dùng được).
- Lần đầu, lệnh cài sẽ tự tải công cụ **adb** chính thức của Google (Android platform-tools) vào một thư mục riêng của bạn (Mac/Linux: `~/.cache/keelson-install`, Windows: `%LOCALAPPDATA%\keelson-install`). Công cụ này được dùng lại cho các lần sau. Lệnh không cần quyền quản trị và không thay đổi gì khác trên máy tính.
- Muốn chọn thẳng đường USB: Mac/Linux thêm `-s -- adb` vào cuối lệnh (`… | sh -s -- adb`); Windows chạy `$env:KEELSON_TARGET='adb'` trước lệnh cài.
- Windows có thể cần cài driver ADB thì mới thấy máy.
- **Nếu máy không hiện**, hãy dùng cách cắm thẻ nhớ vào máy tính.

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
- **Thấy nhiều thẻ / nhiều máy**: lệnh sẽ liệt kê những nơi tìm được. Bạn gõ số của nơi muốn cài rồi bấm Enter.
- **Máy báo "unauthorized" hoặc "offline"**: rút cáp USB rồi cắm lại; nếu màn hình máy hỏi cho phép thì chọn đồng ý; rồi chạy lại lệnh. Thử cáp hoặc cổng USB khác. Không được thì dùng cách cắm thẻ nhớ.
- **"không kết nối được GitHub"** hoặc tải thất bại: kiểm tra Internet rồi chạy lại lệnh. Nếu chưa cài xong thì thẻ không bị thay đổi gì.
- **"không ghi được vào thẻ"**: thẻ đang bị khoá ghi (gạt khoá nhỏ ở cạnh thẻ hoặc adapter) hoặc thẻ đã đầy.

## English

APK Store is an app for the **TrimUI Smart Pro / Smart Pro S** handheld. It lets you find and download Android games and apps from APKVision, APKPure and APKAward straight to the SD card. You then install them with the **APK Installer** app on the device.

### Install

1. Put the TrimUI's SD card into your computer, **or** turn the TrimUI on and plug it into your computer with a USB cable (see [Connecting the device by USB](#connecting-the-device-by-usb)).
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
   The command finds the SD card or the device, downloads the latest version, checks that the download is intact, and copies the app over. If it finds more than one place (for example a card and a device), it asks you to choose.
4. When you see **Done**: if you used the card, eject it safely and put it back in the TrimUI.
5. On the device, open **Apps → APK Store**.

### Connecting the device by USB

- Turn the TrimUI on, wait for the main menu, then plug it into the computer with a **USB data cable** (a charge-only cable will not work).
- The first time, the install command downloads Google's official **adb** tool (Android platform-tools) into a folder of your own (Mac/Linux: `~/.cache/keelson-install`, Windows: `%LOCALAPPDATA%\keelson-install`). It is used again next time. The command needs no administrator rights and changes nothing else on your computer.
- To go straight to USB: on Mac/Linux add `-s -- adb` at the end (`… | sh -s -- adb`); on Windows run `$env:KEELSON_TARGET='adb'` before the install command.
- Windows may need an ADB driver before it can see the device.
- **If the device does not show up**, put the SD card into the computer instead.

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
- **Several cards / devices found**: the command lists what it found. Type the number of the one you want and press Enter.
- **The device says "unauthorized" or "offline"**: unplug the USB cable and plug it in again; if the device's screen asks, allow it; then run the command again. Try another cable or USB port. If it still fails, use the SD card instead.
- **"cannot reach GitHub"** or a failed download: check your Internet connection and run the command again. If the install did not finish, nothing on the card was changed.
- **"cannot write to the card"**: the card is write-protected (check the small lock switch on the card or its adapter), or the card is full.

## Dành cho người phát triển / For developers

```sh
cargo build --release --locked && make release   # out/apkvision-store.zip
bash tests/install_test.sh /path/to/busybox [/path/to/pwsh]                                  # installer: card cases
bash tests/install_adb_test.sh apk install.sh /path/to/busybox [install.ps1 /path/to/pwsh]   # installer: USB (adb) cases, fake adb
```

A tag `vX.Y.Z` (equal to the version in `Cargo.toml`) publishes `apk-store-X.Y.Z.zip` + `.sha256` as a GitHub Release.
