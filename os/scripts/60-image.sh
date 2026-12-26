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

mkdir -p "$S/boot/extlinux"
python3 "$TOP/os/scripts/logo.py" "$TOP" "$S/boot/logo.bmp"
cp "$BUILD/linux/arch/arm64/boot/Image" "$BUILD/linux/arch/arm64/boot/dts/amlogic/meson-g12a-superbird.dtb" "$TOP/os/boot/extlinux.conf" "$S/boot/extlinux/"
fat boot 64M BOOT 54520002
mcopy -s -i "$S/boot.part" "$S/boot/extlinux" "$S/boot/logo.bmp" ::

truncate -s "${ROOT_MIB}M" "$S/root.part"
mkfs.ext4 -q -F -L root -m 0 -O ^has_journal -E lazy_itable_init=0 -d "$BUILD/rootfs/" "$S/root.part"
e2fsck -fn "$S/root.part" > /dev/null

# start and size in MiB. "b" is where updates go, and the space after it becomes "data", both made at the
# first start. app/src/update.rs calls this layout 3.
D=$S/thingrevived.img
truncate -s $((144 + 2 * ROOT_MIB + 4))M "$D"
sgdisk -a 2048 \
  -n 1:4M:+8M -c 1:env -t 1:8300 -n 2:16M:+64M -c 2:boot_a -t 2:8300 -n 3:80M:+"${ROOT_MIB}"M -c 3:root_a -t 3:8300 \
  -n 4:$((80 + ROOT_MIB))M:+64M -c 4:boot_b -t 4:8300 -n 5:$((144 + ROOT_MIB))M:+"${ROOT_MIB}"M -c 5:root_b -t 5:8300 "$D" > /dev/null
put() { dd if="$S/$1.part" of="$D" bs=1M seek="$2" conv=notrunc,sparse status=none; }
put env 4; put boot 16; put root 80
# Ends before anything that a Car Thing has kept, so flashing leaves the phone and the settings alone. This
# cuts off the spare partition table, which the first start writes again.
truncate -s $((80 + ROOT_MIB))M "$D"
cp "$BUILD/superbird-boot.bin" "$S/"
ln -sfn "$S" "$BUILD/stage"

Z=$OUT/ThingRevived-$VERSION-terbium.zip
python3 "$TOP/tools/pack.py" "$S" "$Z" "$VERSION"
python3 "$TOP/tools/check_ids.py" --zip "$Z"
(cd "$OUT" && sha256sum "$(basename "$Z")" > "$(basename "$Z").sha256")
ls -l "$Z"

# The same system as an update for the phone app, for whoever has the key: UPDATE_KEY=update.pem, and in
# BASES the lists of earlier versions, which make it small
if [ -n "${UPDATE_KEY:-}" ]; then
  set --; for b in ${BASES:-}; do set -- "$@" --base "$b"; done
  python3 "$TOP/tools/update.py" --rootfs "$BUILD/rootfs/" --boot "$S/boot" --version "$VERSION" --key "$UPDATE_KEY" --out "$OUT/update" "$@"
fi
