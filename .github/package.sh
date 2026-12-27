#!/bin/bash
# Puts the parts that system.yml made together and signs them: package.sh PARTS KEYS OUT
set -euo pipefail
sudo apt-get update -qq && sudo apt-get install -y -qq mtools dosfstools gdisk u-boot-tools python3-pil openjdk-21-jdk-headless aapt zipalign apksigner
JAVA_HOME=/usr/lib/jvm/java-21-openjdk-$(dpkg --print-architecture); PATH=$JAVA_HOME/bin:$PATH
B=$BUILD/linux/arch/arm64/boot; mkdir -p "$B/dts/amlogic"
mv "$1/linux/Image" "$B/"; mv "$1/linux/meson-g12a-superbird.dtb" "$B/dts/amlogic/"; mv "$1/boot/superbird-boot.bin" "$BUILD/"
sudo tar --xattrs --xattrs-include='*' --numeric-owner -C "$BUILD" -xpf "$1/rootfs/rootfs.tar.zst"
cat "$BUILD/rootfs/usr/share/thingrevived/version"
# what the versions that are out there have in common, from the last release
[ -s base.list.gz ] || cp os/update-base.list.gz base.list.gz
sudo env PATH="$PATH" JAVA_HOME="$JAVA_HOME" BUILD="$BUILD" BASES="$PWD/base.list.gz" UPDATE_KEY="$2/update.pem" KEY="$2" os/scripts/70-release.sh "$3"
sudo chown -R "$USER" "$3"; cp base.list.gz "$3/"
