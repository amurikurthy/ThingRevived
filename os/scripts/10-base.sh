#!/bin/bash
# Ubuntu 24.04 arm64 base folder, made once and copied by 50-rootfs.sh. Runs as root, on arm64 or with qemu-user
# binfmt registered.
set -euo pipefail
. "$(dirname "$0")/versions.sh"
W=${1:?folder to make}
MIRROR=${MIRROR:-$UBUNTU_URL}
CA=${SSL_CERT_FILE:-/etc/ssl/certs/ca-certificates.crt}
mkdir -p "$W"
# it would add certificates by itself, because of the https
debootstrap --arch=arm64 --variant=minbase --components=main,universe --exclude=ca-certificates,openssl \
 noble "$W" "$MIRROR"
cat > "$W/etc/apt/sources.list" <<S
deb $MIRROR noble main universe
deb $MIRROR noble-updates main universe
deb $MIRROR noble-security main universe
S
printf '#!/bin/sh\nexit 101\n' > "$W/usr/sbin/policy-rc.d"; chmod +x "$W/usr/sbin/policy-rc.d"
export DEBIAN_FRONTEND=noninteractive LC_ALL=C
# the system brings no certificates of its own yet, and apt needs them for https
cp "$CA" "$W/tmp/ca.crt"; echo 'Acquire { https::CAInfo "/tmp/ca.crt"; Retries "5"; };' > "$W/etc/apt/apt.conf.d/99build"
chroot "$W" apt-get update -qq
chroot "$W" apt-get install -y -qq --no-install-recommends \
  systemd systemd-sysv udev dbus kmod \
  bluez gpiod libubootenv-tool \
  libgl1-mesa-dri libgbm1 libegl1 libgles2 libegl-mesa0 libinput10 libxkbcommon0 xkb-data \
  libfontconfig1 fonts-droid-fallback tzdata \
  gdisk dosfstools e2fsprogs fdisk bsdextrautils procps iproute2 \
  openssh-server
chroot "$W" apt-get clean
# the day that each account was made, which is only the day of this build
sed -i -E 's/^([^:]*:[^:]*:)[0-9]+:/\120813:/' "$W/etc/shadow" "$W/etc/shadow-"
rm -f "$W/usr/sbin/policy-rc.d" "$W/tmp/ca.crt" "$W/etc/apt/apt.conf.d/99build"
touch "$W/.complete"
