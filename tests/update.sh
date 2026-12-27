#!/bin/bash
# Does the update inside the phone app turn an older system into the one that the ZIP flashes? The Car Thing's own code
# puts it in. The older system has only what every version so far has in common, so it stands for all of them.
#   sudo tests/update.sh ZIP APK BASE.list.gz PROGRAM     PROGRAM is what `cargo test --no-run` made
set -euo pipefail
ZIP=$(realpath "$1") APK=$(realpath "$2") BASE=$(realpath "$3") RUN=$(realpath "$4")
HERE=$(cd "$(dirname "$0")" && pwd)
W=$(mktemp -d /var/tmp/tr-update.XXXXXX); mkdir "$W"/{part,old,boot,boot.new}
trap 'mountpoint -q "$W/part" && umount "$W/part"; rm -rf "$W"' EXIT
python3 - "$ZIP" "$APK" "$W" <<'P'
import sys, zipfile
zipfile.ZipFile(sys.argv[1]).extract("thingrevived.img", sys.argv[3])
zipfile.ZipFile(sys.argv[2]).extract("assets/car.update", sys.argv[3])
P
mcopy -s -i "$W/thingrevived.img@@16M" ::extlinux ::logo.bmp "$W/boot.new/"
mount -o ro,loop,offset=$((80 << 20)),sizelimit=$((448 << 20)) "$W/thingrevived.img" "$W/part"
rsync -aHAX --exclude=/lost+found "$W/part/" "$W/old/"; cp -r "$W/boot.new/." "$W/boot/"
python3 - "$BASE" "$W/old" "$W/boot" <<'P'
import gzip, hashlib, json, os, pathlib, sys
base = json.loads(gzip.decompress(pathlib.Path(sys.argv[1]).read_bytes()))
for part, top in (("root", sys.argv[2]), ("boot", sys.argv[3])):
    have, kept, gone = {(e["p"], e["h"]) for e in base[part]}, 0, 0
    for d, _, files in os.walk(top):
        for f in (os.path.join(d, n) for n in files):
            if os.path.islink(f): continue
            if (os.path.relpath(f, top), hashlib.sha256(pathlib.Path(f).read_bytes()).hexdigest()) in have: kept += 1
            else: pathlib.Path(f).write_text("from an older version"); gone += 1
    pathlib.Path(top, "left-over").write_text("x")
    print(f"{'::notice::' if 'GITHUB_ACTIONS' in os.environ else '        '}{part}: {kept} files that every version has, {gone} that the update has to bring")
P
KEY=$(cat "$HERE/../os/update-key.pub") UPDATE=$W/assets/car.update SYSTEM=$W/old BOOT=$W/boot "$RUN" --ignored --exact update::tests::a_real_one
# byte for byte, with owners, modes and links
[ -z "$(rsync -aHAXnci --no-times --omit-dir-times --delete --exclude=/lost+found "$W/part/" "$W/old/" | grep -v '^\.d\.\.t\|^\.f\.\.t' | tee /dev/stderr)" ] && diff -r "$W/boot.new" "$W/boot"
echo "ok      the update makes the system that the ZIP flashes"
