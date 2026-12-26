#!/bin/sh
# sign_update.sh APP VERSION OUT_DIR: makes app.gz, app.txt and app.sig, the three files of an update.
# THINGREVIVED_UPDATE_KEY is the file with the private key. What they mean: os/rootfs/usr/lib/thingrevived/update
set -eu
gzip -9nc "$1" > "$3/app.gz"
printf 'thingrevived-app 1\nversion %s\nsize %s\nsha256 %s\npacked %s\n' "$2" "$(stat -c %s "$1")" "$(sha256sum < "$1" | cut -d ' ' -f 1)" "$(stat -c %s "$3/app.gz")" > "$3/app.txt"
openssl pkeyutl -sign -inkey "$THINGREVIVED_UPDATE_KEY" -rawin -in "$3/app.txt" -out "$3/app.sig"
