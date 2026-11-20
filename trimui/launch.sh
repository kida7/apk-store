#!/bin/sh
# TrimUI Apps entry: APK Store (APKVision & APKPure)
cd "$(dirname "$0")" || exit 1
[ -f ./apkvision-store ] || { echo "APK Store binary is missing" > /tmp/apkvision-store.log; exit 1; }
# Always execute from /tmp to ensure execution regardless of SD card filesystem permissions or noexec mounts
cp -f ./apkvision-store /tmp/apkvision-store
chmod +x /tmp/apkvision-store
TP_CACERT="$PWD/cacert.pem" /tmp/apkvision-store > /tmp/apkvision-store.log 2>&1
