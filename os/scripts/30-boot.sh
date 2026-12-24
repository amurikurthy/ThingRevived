#!/bin/bash
# Mainline u-boot, signed and packed into the image for the two eMMC boot partitions.
# The result holds Amlogic's first-stage loader and a signature bundle, both taken from Spotify's
# own firmware. They are fetched from superbird-fip-tools here and must not be put in this repository.
set -euo pipefail
. "$(dirname "$0")/versions.sh"
U=$BUILD/uboot; T=$BUILD/fiptools
fetch "$UBOOT_URL" "$UBOOT_REV" "$U"
fetch "$FIPTOOLS_URL" "$FIPTOOLS_REV" "$T"
make -C "$U" -s spotify_carthing_defconfig
make -C "$U" -s -j"$JOBS" CROSS_COMPILE=$CROSS_COMPILE u-boot.bin
(cd "$T/fip-tool" && CGO_ENABLED=0 go build -o "$BUILD/fip-tool" .)
"$BUILD/fip-tool" sign -k "$T/keys/aml-user-key.sig" -o "$BUILD/fip-out" "$U/u-boot.bin"
"$BUILD/fip-tool" flash ours --stock-bootloader "$T/stock.bootloader.bin" --signed-fip "$BUILD/fip-out/u-boot.bin.spotify.encrypt" -o "$BUILD/superbird-boot.bin" --dry-run
