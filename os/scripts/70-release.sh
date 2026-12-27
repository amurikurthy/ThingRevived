#!/bin/bash
# The two files of a release, made from the system of the ZIP that versions.sh names. Run as root.
#   APP=arm64-app UPDATE_KEY=update.pem KEY=folder-with-the-APK-key os/scripts/70-release.sh SYSTEM.zip OUT
# Linux, Ubuntu, the boot loader and the radio's firmware stay byte for byte what has run on a real Car Thing. What
# comes from this repository is new: the app, the files in os/rootfs, and the boot picture. That also keeps the
# update for the phone app small. For another system, run build.sh, try its ZIP, and name that one instead.
set -euo pipefail
. "$(dirname "$0")/versions.sh"
SYSTEM=$(realpath "$1"); mkdir -p "$2"; OUT=$(realpath "$2"); APP=$(realpath "$APP"); UPDATE_KEY=$(realpath "$UPDATE_KEY"); KEY=$(realpath "$KEY")
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$TOP/app/Cargo.toml" | head -n 1)
# checked before anything is made, because phones and Car Things refuse whatever another key signed
[ "$(openssl pkey -in "$UPDATE_KEY" -pubout -outform DER | tail -c 32 | od -An -v -tx1 | tr -d ' \n')" = "$(cat "$TOP/os/update-key.pub")" ] || { echo "UPDATE_KEY is not the key that Car Things trust" >&2; exit 1; }
[ "$(openssl pkey -inform DER -in "$KEY/key.pk8" -pubout)" = "$(openssl x509 -in "$KEY/cert.pem" -noout -pubkey)" ] || { echo "the APK key does not belong to its certificate" >&2; exit 1; }
echo "$SYSTEM_SHA256  $SYSTEM" | sha256sum -c --quiet
file "$APP" | grep -q "ARM aarch64" || { echo "$APP is not the app for the Car Thing" >&2; exit 1; }

W=$(mktemp -d "$BUILD/release.XXXXXX"); mkdir -p "$W"/{zip,part,rootfs,linux/arch/arm64/boot/dts/amlogic}
trap 'mountpoint -q "$W/part" && umount "$W/part"; rm -rf "$W"' EXIT
python3 -c 'import sys, zipfile; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])' "$SYSTEM" "$W/zip"
cp "$W/zip/superbird-boot.bin" "$W/"
for f in Image meson-g12a-superbird.dtb; do mcopy -i "$W/zip/thingrevived.img@@16M" "::extlinux/$f" "$W/$f"; done
mv "$W/Image" "$W/linux/arch/arm64/boot/"; mv "$W/meson-g12a-superbird.dtb" "$W/linux/arch/arm64/boot/dts/amlogic/"
mount -o ro,loop,offset=$((80 << 20)),sizelimit=$((448 << 20)) "$W/zip/thingrevived.img" "$W/part"
rsync -aHAX --exclude=/lost+found "$W/part/" "$W/rootfs/"
umount "$W/part"; rm -r "$W/zip"

# what this repository has to say
(cd "$TOP/os/rootfs" && find . -type l -o -type f | sort) | while read -r f; do
  t=$W/rootfs/$f; mkdir -p "$(dirname "$t")"; rm -f "$t"
  cp -a "$TOP/os/rootfs/$f" "$t"; chown -h 0:0 "$t"
  [ -L "$t" ] || chmod "$([ -x "$t" ] && echo 755 || echo 644)" "$t"
done
install -m 755 "$APP" "$W/rootfs/usr/bin/thingrevived"
install -m 644 "$TOP/LICENSE" "$TOP/NOTICE.md" "$W/rootfs/usr/share/thingrevived/"
echo "$VERSION" > "$W/rootfs/usr/share/thingrevived/version"

BUILD=$W OUT=$OUT BASES=$TOP/os/update-base.list.gz UPDATE_KEY=$UPDATE_KEY bash "$TOP/os/scripts/60-image.sh"
mkdir -p "$BUILD/phone"
CAR=$OUT/update BUILD=$BUILD KEY=$KEY sh "$TOP/phone/build.sh"
cp "$BUILD/phone/ThingRevived-$VERSION.apk" "$OUT/"
python3 "$TOP/tools/check_ids.py" --zip "$OUT/ThingRevived-$VERSION.apk"
rm -r "$OUT/update" "$OUT/ThingRevived-$VERSION-terbium.zip.sha256"

# the notes: this version's part of docs/CHANGES.md, what holds for all of them, and the checksums
(
  cd "$OUT"
  sha256sum "ThingRevived-$VERSION-terbium.zip" "ThingRevived-$VERSION.apk" > SHA256SUMS
  new=$(awk -v v="## $VERSION" '$0 == v {on = 1; next} /^## /{on = 0} on' "$TOP/docs/CHANGES.md")
  [ -n "${new//[[:space:]]/}" ] || { echo "docs/CHANGES.md has nothing under ## $VERSION" >&2; exit 1; }
  awk '/^<!-- new -->$/{while ((getline l < "/dev/stdin") > 0) print l; next} {print}' "$TOP/.github/release.md" <<< "$new" | sed "s/VERSION/$VERSION/g" > notes.md
  printf '\n## SHA-256\n\n```\n%s\n```\n' "$(cat SHA256SUMS)" >> notes.md
)
ls -l "$OUT"
