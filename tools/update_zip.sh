#!/bin/bash
# update_zip.sh OLD.zip APP OUT_DIR: a flashable ZIP of this version from the one before, on Linux.
# Takes the boot loader, kernel and radio firmware from OLD.zip, which can't be published, and puts this
# version's app and files into its system partition. Only right while the kernel and packages are the same.
# Needs e2fsprogs, python3 and unzip, and no root.
set -euo pipefail
OLD=$(realpath "$1"); APP=$(realpath "$2"); OUT=$(realpath "$3")
TOP=$(cd "$(dirname "$0")/.." && pwd)
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$TOP/app/Cargo.toml" | head -n 1)
S=$(mktemp -d); trap 'rm -rf "$S"' EXIT
unzip -q "$OLD" superbird-boot.bin config.img thingrevived.img -d "$S"
AT=80; MIB=$(($(stat -c %s "$S/thingrevived.img") / 1048576 - AT))
dd if="$S/thingrevived.img" of="$S/root.part" bs=1M skip=$AT count=$MIB status=none
e2fsck -fn "$S/root.part" > /dev/null

mkdir "$S/new"; cp -r "$TOP/os/rootfs/." "$S/new/"
mkdir -p "$S/new/usr/bin"; cp "$APP" "$S/new/usr/bin/thingrevived"; chmod 755 "$S/new/usr/bin/thingrevived"
echo "$VERSION" > "$S/new/usr/lib/thingrevived/version"
ask() { debugfs -R "$1" "$S/root.part" 2>/dev/null; }
(cd "$S/new" && find . -type f | sed 's|^\./||' | sort) > "$S/list"
: > "$S/changed"
while read -r f; do
  rm -f "$S/was"; ask "dump \"/$f\" \"$S/was\"" > /dev/null || true
  [ -f "$S/was" ] && cmp -s "$S/was" "$S/new/$f" && continue
  echo "$f" >> "$S/changed"
  mode=$([ -x "$S/new/$f" ] && echo 0100755 || echo 0100644)
  [ ! -f "$S/was" ] || printf 'rm "/%s"\n' "$f"
  printf 'write "%s" "/%s"\nsif "/%s" mode %s\nsif "/%s" uid 0\nsif "/%s" gid 0\n' "$S/new/$f" "$f" "$f" "$mode" "$f" "$f"
done < "$S/list" > "$S/cmds"
debugfs -w -f "$S/cmds" "$S/root.part" > "$S/log" 2>&1
e2fsck -fn "$S/root.part" > /dev/null || { cat "$S/log"; exit 1; }
# debugfs doesn't say when something failed, so everything is read back
while read -r f; do
  ask "dump \"/$f\" \"$S/is\"" > /dev/null; cmp "$S/is" "$S/new/$f"
  ask "stat \"/$f\"" | grep -qE "Mode: +0$([ -x "$S/new/$f" ] && echo 755 || echo 644)" && ask "stat \"/$f\"" | grep -qE "User: +0 +Group: +0 "
done < "$S/changed"
echo "changed in the system partition:"; sed 's/^/  /' "$S/changed"

dd if="$S/root.part" of="$S/thingrevived.img" bs=1M seek=$AT conv=notrunc status=none
Z=$OUT/ThingRevived-$VERSION-terbium.zip
python3 "$TOP/tools/pack.py" "$S" "$Z" "$VERSION"
python3 "$TOP/tools/check_ids.py" --zip "$Z"
ls -l "$Z"
