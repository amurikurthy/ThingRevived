#!/bin/bash
# The two files of a release, signed, from what 20 to 50 made. Run as root.
#   UPDATE_KEY=update.pem KEY=folder-with-the-APK-key os/scripts/70-release.sh OUT
# BASES are the lists of what earlier versions have, for the update that the phone app brings. The repository's one
# covers every version until 0.3.6. Each release has the list for the one after it.
set -euo pipefail
. "$(dirname "$0")/versions.sh"
mkdir -p "$1"; OUT=$(realpath "$1"); UPDATE_KEY=$(realpath "$UPDATE_KEY"); KEY=$(realpath "$KEY")
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$TOP/app/Cargo.toml" | head -n 1)
# checked before anything is made, because phones and Car Things refuse whatever another key signed
[ "$(openssl pkey -in "$UPDATE_KEY" -pubout -outform DER | tail -c 32 | od -An -v -tx1 | tr -d ' \n')" = "$(cat "$TOP/os/update-key.pub")" ] || { echo "UPDATE_KEY is not the key that Car Things trust" >&2; exit 1; }
cp "$TOP/phone/release.crt" "$KEY/cert.pem"
[ "$(openssl pkey -inform DER -in "$KEY/key.pk8" -pubout)" = "$(openssl x509 -in "$KEY/cert.pem" -noout -pubkey)" ] || { echo "the APK key does not belong to phone/release.crt" >&2; exit 1; }

OUT=$OUT BASES=${BASES:-$TOP/os/update-base.list.gz} UPDATE_KEY=$UPDATE_KEY bash "$TOP/os/scripts/60-image.sh"
mkdir -p "$BUILD/phone"
CAR=$OUT/update BUILD=$BUILD KEY=$KEY sh "$TOP/phone/build.sh"
cp "$BUILD/phone/ThingRevived-$VERSION.apk" "$OUT/"
python3 "$TOP/tools/check_ids.py" --zip "$OUT/ThingRevived-$VERSION.apk"
mv "$OUT/update/update-base.list.gz" "$OUT/"
rm -r "$OUT/update" "$OUT/ThingRevived-$VERSION-terbium.zip.sha256"
(cd "$OUT" && sha256sum "ThingRevived-$VERSION-terbium.zip" "ThingRevived-$VERSION.apk" > SHA256SUMS)
ls -l "$OUT"
