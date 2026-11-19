#!/bin/sh
# TrimUI Apps entry: APKVision Store
cd "$(dirname "$0")" || exit 1
BIN=./apkvision-store
[ -f "$BIN" ] || { echo "APKVision Store binary is missing (re-extract the installer at SD card root)" > /tmp/apkvision-store.log; exit 1; }
# exFAT keeps no exec bit: run a /tmp copy when the card's file is not executable
[ -x "$BIN" ] || { cp ./apkvision-store /tmp/apkvision-store && chmod +x /tmp/apkvision-store && BIN=/tmp/apkvision-store; }
TP_CACERT="$PWD/cacert.pem" "$BIN" > /tmp/apkvision-store.log 2>&1
