#!/bin/bash
# Disk image and the Terbium ZIP. Run as root (file ownership inside the system partition).
set -euo pipefail
. "$(dirname "$0")/versions.sh"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$TOP/app/Cargo.toml" | head -n 1)
S=$(mktemp -d "$BUILD/stage.XXXXXX")
OUT=${OUT:-$TOP/out}; mkdir -p "$OUT"
ROOT_MIB=${ROOT_MIB:-448}
fat() { truncate -s 0 "$S/$1.part"; truncate -s "$2" "$S/$1.part"; mkfs.vfat -n "$3" -i "$4" "$S/$1.part" > /dev/null; }

# small settings read by the boot loader
mkenvimage -s 0x10000 -o "$S/uboot.env" "$TOP/os/boot/uboot-env.txt"
fat env 8M ENV 54520001
mcopy -i "$S/env.part" "$S/uboot.env" ::uboot.env

python3 "$TOP/os/scripts/logo.py" "$TOP" "$S/logo.bmp"
fat boot 64M BOOT 54520002
mmd -i "$S/boot.part" ::extlinux
mcopy -i "$S/boot.part" "$BUILD/linux/arch/arm64/boot/Image" "$BUILD/linux/arch/arm64/boot/dts/amlogic/meson-g12a-superbird.dtb" "$TOP/os/boot/extlinux.conf" ::extlinux/
mcopy -i "$S/boot.part" "$S/logo.bmp" ::logo.bmp

# Room for a personal Client ID, blank here. tools/personal_zip.py fills it in on the owner's computer.
printf '# ThingRevived personal settings\nclient_id=%-32s\n' '' > "$S/config.txt"
fat config 4M CONFIG 54520003
mcopy -i "$S/config.part" "$S/config.txt" ::config.txt

truncate -s "${ROOT_MIB}M" "$S/root.part"
mkfs.ext4 -q -F -L root -m 0 -O ^has_journal -E lazy_itable_init=0 -d "$BUILD/rootfs/" "$S/root.part"
e2fsck -fn "$S/root.part" > /dev/null

# start and size in MiB. The space after the last one becomes "data" at the first start.
D=$S/thingrevived.img
truncate -s $((80 + ROOT_MIB + 4))M "$D"
sgdisk -a 2048 \
  -n 1:4M:+8M -c 1:env -t 1:8300 -n 2:12M:+4M -c 2:config -t 2:8300 \
  -n 3:16M:+64M -c 3:boot_a -t 3:8300 -n 4:80M:+"${ROOT_MIB}"M -c 4:root_a -t 4:8300 "$D" > /dev/null
put() { dd if="$S/$1.part" of="$D" bs=1M seek="$2" conv=notrunc,sparse status=none; }
# config stays empty in the disk image and is written by its own step, so a personal build only changes that file
put env 4; put boot 16; put root 80
# Ends exactly where "data" begins, so flashing a newer version leaves the phone, the Spotify link and
# the settings alone. This cuts off the spare partition table, which the first start writes again.
truncate -s $((80 + ROOT_MIB))M "$D"
cp "$S/config.part" "$S/config.img"
cp "$BUILD/superbird-boot.bin" "$S/"
ln -sfn "$S" "$BUILD/stage"

Z=$OUT/ThingRevived-$VERSION-terbium.zip
python3 "$TOP/tools/pack.py" "$S" "$Z" "$VERSION"
python3 "$TOP/tools/check_ids.py" --zip "$Z"
(cd "$OUT" && sha256sum "$(basename "$Z")" > "$(basename "$Z").sha256")
ls -l "$Z"
