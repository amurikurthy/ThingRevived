#!/bin/bash
# Ubuntu 24.04 arm64 base folder, made once and copied by 50-rootfs.sh. Runs as root with qemu-user
# binfmt registered.
set -euo pipefail
W=${1:?folder to make}
MIRROR=${MIRROR:-http://ports.ubuntu.com/ubuntu-ports}
mkdir -p "$W"
debootstrap --arch=arm64 --variant=minbase --components=main,universe \
  --include=ca-certificates noble "$W" "$MIRROR"
cat > "$W/etc/apt/sources.list" <<S
deb $MIRROR noble main universe
deb $MIRROR noble-updates main universe
deb $MIRROR noble-security main universe
S
printf '#!/bin/sh\nexit 101\n' > "$W/usr/sbin/policy-rc.d"; chmod +x "$W/usr/sbin/policy-rc.d"
export DEBIAN_FRONTEND=noninteractive LC_ALL=C
chroot "$W" apt-get update -qq
chroot "$W" apt-get install -y -qq --no-install-recommends \
  systemd systemd-sysv systemd-resolved systemd-timesyncd udev dbus kmod \
  bluez gpiod libubootenv-tool \
  libgl1-mesa-dri libgbm1 libegl1 libgles2 libegl-mesa0 libinput10 libxkbcommon0 xkb-data \
  libfontconfig1 fonts-droid-fallback tzdata \
  gdisk dosfstools e2fsprogs fdisk bsdextrautils procps iproute2 iputils-ping \
  openssh-server
chroot "$W" apt-get clean
rm -f "$W/usr/sbin/policy-rc.d"
touch "$W/.complete"
