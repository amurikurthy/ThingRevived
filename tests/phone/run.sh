#!/bin/bash
# The flashed image and a pretend phone, each in its own machine, joined by an emulated radio.
# usage: run.sh FLASHED.img PHONE.img PHONE_KERNEL BTVIRT OUT_DIR
# The image under test is copied and gets one extra unit, which attaches the emulated radio in place
# of the Broadcom chip. Everything else in it is what gets flashed.
# KEEP=1 writes to the phone's disk and leaves the Car Thing's in OUT_DIR/car.img, so that a second run
# finds the two of them paired.
# APP=1 gives the phone the app's own code and no tethering. That code runs on this computer, as
# tests/app.sh phone starts it (HARNESS is the folder with its classes), and the pretend phone passes its Bluetooth channel on.
set -euo pipefail
DISK=$1 PHONE=$2 KERNEL=$3 BTVIRT=$4 OUT=$5
HERE=$(cd "$(dirname "$0")" && pwd); mkdir -p "$OUT/car" "$OUT/phone"
W=$(mktemp -d /var/tmp/tr-phone.XXXXXX)
cp --sparse=always "$DISK" "$W/car.img"
cat > "$W/unit" <<'U'
[Unit]
Description=Emulated radio (test only)
DefaultDependencies=no
After=systemd-udevd.service
Before=bluetooth.service
Wants=bluetooth.service
[Service]
ExecStart=/usr/bin/btattach -B /dev/hvc0 -P h4 -N
Restart=on-failure
U
printf 'write %s /etc/systemd/system/test-radio.service\nsymlink /etc/systemd/system/sysinit.target.wants/test-radio.service /etc/systemd/system/test-radio.service\n' "$W/unit" > "$W/cmds"
debugfs -w -f "$W/cmds" "$W/car.img?offset=$((80 * 1048576))" > /dev/null 2>&1
if [ -n "${APP:-}" ]; then
  APP_PORT=8198 python3 "$HERE/../mock.py" 8199 2> "$OUT/phone/mock.log" & X=$!
  CLIENT_ID=$(printf 'ab%.0s' $(seq 16)) KEPT=${KEPT:-} java -cp "$HARNESS" Harness 8190 8191 http://127.0.0.1:8199 0 2> "$OUT/phone/app.log" & X="$X $!"
fi
"$BTVIRT" -d "-s$W" > "$OUT/radio.log" 2>&1 & R=$!
sleep 1; S=$(ls "$W"/bt-server-bredr)
qemu-system-aarch64 -M virt -cpu cortex-a53 -smp 2 -m 512 -display none -kernel "$KERNEL" \
  -append "root=/dev/vda rw console=ttyAMA0 quiet init=/phone/init phone.link=${LINK:-1} phone.app=${APP:-0}" \
  -drive "file=$PHONE,format=raw,if=none,id=d,snapshot=$([ -n "${KEEP:-}" ] && echo off || echo on)" -device virtio-blk-device,drive=d \
  -chardev "socket,id=bt,path=$S" -device virtio-serial-device -device virtconsole,chardev=bt ${APP:+-netdev user,id=n,restrict=off -device virtio-net-device,netdev=n} -serial "file:$OUT/phone/console.log" -monitor none & P=$!
trap 'kill $P $R ${X:-} 2>/dev/null' EXIT
M=http://10.77.0.1:8099
python3 "$HERE/../emulator.py" --extra systemd.getty_auto=no ${KEEP:+--keep} "$W/car.img" "$OUT/car" --serial "$S" --script "${SCRIPT:-$HERE/steps.txt}" \
  --env THINGREVIVED_API=$M/api --env THINGREVIVED_ACCOUNTS=$M/acc --env THINGREVIVED_LRCLIB=$M/lrc --env THINGREVIVED_MB=$M/mb --env THINGREVIVED_CAA=$M/caa --env THINGREVIVED_METEO=$M/meteo --env THINGREVIVED_GEO=$M/geo --env THINGREVIVED_RADAR=$M/radar --env THINGREVIVED_MAP=$M/map || true
grep -a PHONE "$OUT/phone/console.log" || true
[ -z "${KEEP:-}" ] || mv "$W/car.img" "$OUT/car.img"
