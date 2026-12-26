#!/bin/bash
# The system partition: Ubuntu 24.04 packages, cut down, with our files on top. Run as root.
# Each run unpacks into a new folder, and what is not wanted is never unpacked.
set -euo pipefail
. "$(dirname "$0")/versions.sh"
W=$(mktemp -d "$BUILD/rootfs.XXXXXX"); chmod 755 "$W"
B=$BUILD/base
[ -f "$B/.complete" ] || "$(dirname "$0")/10-base.sh" "$B"
rsync -aHX --exclude-from="$TOP/os/scripts/rootfs.exclude" "$B/" "$W/"
mkdir -p "$W"/{var,boot,mnt/uboot-env,mnt/config,usr/lib/firmware/brcm,usr/share/thingrevived}
# exact versions, so the source of every package can be found again
awk '/^Package:/{p=$2} /^Version:/{v=$2} /^Source:/{s=$2} /^$/{print p, v, s; s=""}' "$B/var/lib/dpkg/status" > "$W/usr/share/thingrevived/packages.txt"

# links inside the system point at paths on the device, so nothing may be written through one here
cp -a --remove-destination "$TOP/os/rootfs/." "$W/"
for f in etc/machine-id etc/hostname etc/hosts etc/locale.conf etc/shadow; do [ ! -L "$W/$f" ] || { echo "$f is a link" >&2; exit 1; }; done
chown -R 0:0 "$W/etc" "$W/usr/lib/thingrevived"
chown 0:42 "$W/etc/shadow"
install -m 755 "$BUILD/thingrevived" "$W/usr/bin/thingrevived"
sed -n 's/^version = "\(.*\)"/\1/p' "$TOP/app/Cargo.toml" | head -n 1 > "$W/usr/lib/thingrevived/version"
install -m 644 "$TOP/LICENSE" "$TOP/NOTICE.md" "$W/usr/share/thingrevived/"

# Broadcom's radio firmware. Proprietary: fetched at build time, never kept in this repository.
if [ ! -f "$BUILD/BCM20703A2.hcd" ]; then
  fetch "$META_URL" "$META_REV" "$BUILD/yocto-superbird"
  cp "$BUILD/yocto-superbird/meta-superbird/recipes-bsp/superbird-firmware/files/brcm/BCM20703A2.hcd" "$BUILD/"
fi
install -m 644 "$BUILD/BCM20703A2.hcd" "$W/usr/lib/firmware/brcm/BCM20703A2.hcd"

: > "$W/etc/machine-id"
echo thingrevived > "$W/etc/hostname"
printf '127.0.0.1 localhost thingrevived\n::1 localhost\n' > "$W/etc/hosts"
echo LANG=C.UTF-8 > "$W/etc/locale.conf"
ln -sfn /run/systemd/resolve/stub-resolv.conf "$W/etc/resolv.conf"
ln -sfn /usr/share/zoneinfo/UTC "$W/etc/localtime"
# no password anywhere: nobody can sign in until Settings makes one for the USB cable
sed -i 's|^root:[^:]*:|root:*:|' "$W/etc/shadow"
install -m 600 "$W/etc/shadow" "$W/usr/lib/thingrevived/shadow"

S="systemctl --root=$W --quiet"
$S set-default multi-user.target
$S enable thingrevived.service thingrevived-storage.service thingrevived-speed.service thingrevived-bluetooth.service thingrevived-usb.service thingrevived-good.path \
  systemd-networkd.service systemd-resolved.service systemd-timesyncd.service bluetooth.service
for u in apt-daily.timer apt-daily-upgrade.timer dpkg-db-backup.timer e2scrub_all.timer e2scrub_reap.service fstrim.timer motd-news.timer man-db.timer \
  ssh.service ssh.socket getty@tty1.service serial-getty@ttyAML0.service console-getty.service systemd-networkd-wait-online.service systemd-hwdb-update.service \
  systemd-journal-flush.service systemd-update-utmp.service systemd-update-utmp-runlevel.service systemd-boot-update.service systemd-pcrlock-make-policy.service \
  systemd-machine-id-commit.service systemd-firstboot.service systemd-random-seed.service systemd-tpm2-setup.service systemd-tpm2-setup-early.service systemd-pcrmachine.service \
  systemd-pcrphase.service systemd-pcrphase-sysinit.service systemd-journal-catalog-update.service systemd-update-done.service systemd-logind.service systemd-user-sessions.service sys-kernel-tracing.mount dev-hugepages.mount dev-mqueue.mount; do
  ln -sfn /dev/null "$W/etc/systemd/system/$u"
done

for f in usr/bin/thingrevived usr/bin/openssl usr/libexec/bluetooth/bluetoothd usr/bin/gpioset usr/bin/fw_setenv usr/sbin/sshd usr/bin/btattach usr/sbin/sgdisk; do
  needs=$(chroot "$W" ldd "/$f")
  if echo "$needs" | grep "not found"; then echo "missing library for $f" >&2; exit 1; fi
done
ln -sfn "$W" "$BUILD/rootfs"
du -sm "$W"
