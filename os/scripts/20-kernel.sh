#!/bin/bash
# Linux with the Car Thing drivers. Output: Image and the device tree.
set -euo pipefail
. "$(dirname "$0")/versions.sh"
K=$BUILD/linux
fetch "$LINUX_URL" "$LINUX_REV" "$K" "refs/tags/$LINUX_TAG"
if [ ! -f "$K/.thingrevived" ]; then
  for p in "$TOP"/os/kernel/*.patch; do patch -d "$K" -p1 -s < "$p"; done
  # times that are always the same, for the kernel itself and for the empty file system inside it
  sed -i -e "s/^\(include.*build-version-auto = \).*/\1$KERNEL_COUNT/" -e "s/^\(include.*build-timestamp-auto = \).*/\1$KERNEL_MADE/" "$K/init/Makefile"
  sed -i "s/\$(if \$(KBUILD_BUILD_TIMESTAMP), -d .*/-d \"$KERNEL_FIRST_MADE\" \\\\/" "$K/usr/Makefile"
  touch "$K/.thingrevived"
fi
cp "$TOP/os/kernel/meson-g12a-superbird.dts" "$K/arch/arm64/boot/dts/amlogic/"
grep -q superbird "$K/arch/arm64/boot/dts/amlogic/Makefile" || echo 'dtb-$(CONFIG_ARCH_MESON) += meson-g12a-superbird.dtb' >> "$K/arch/arm64/boot/dts/amlogic/Makefile"
# The name it has had from the start, and not what git thinks of the folder. And the folder it was made in at first, which
# is only in what gets cut off at the end, but the checksum of that stays
export LOCALVERSION=-dirty KCFLAGS="-fdebug-prefix-map=$K=/root/build/linux" KAFLAGS="-fdebug-prefix-map=$K=/root/build/linux"
export ARCH=arm64 CROSS_COMPILE KBUILD_BUILD_USER=thingrevived KBUILD_BUILD_HOST=build
make -C "$K" -s defconfig
(cd "$K" && scripts/kconfig/merge_config.sh -m .config "$TOP"/os/kernel/{superbird,superbird-disable,thingrevived}.cfg > /dev/null)
make -C "$K" -s olddefconfig
make -C "$K" -j"$JOBS" -s Image amlogic/meson-g12a-superbird.dtb
