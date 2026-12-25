#!/bin/sh
# Runs the whole app against the stand-in services and saves its screens. No account, no network.
set -eu
cd "$(dirname "$0")/.."
OUT=${1:-$PWD/out/shots}
T=$(mktemp -d)
mkdir -p "$OUT" "$T/state"
# an invented Client ID, made here so that none is ever in a tracked file
printf 'client_id=%s\n' "$(printf 'ab%.0s' 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16)" > "$T/config.txt"
APP_PORT=8098 python3 tests/mock.py 8099 2> "$T/mock.log" & MOCK=$!
trap 'kill $MOCK; rm -rf "$T"' EXIT
sleep 1
M=http://127.0.0.1:8099
export THINGREVIVED_STATE="$T/state" THINGREVIVED_CONFIG="$T/config.txt" THINGREVIVED_SHOTS="$OUT" THINGREVIVED_PORT=8098 THINGREVIVED_IFACE=lo \
  THINGREVIVED_API=$M/api THINGREVIVED_ACCOUNTS=$M/acc THINGREVIVED_LRCLIB=$M/lrc THINGREVIVED_MB=$M/mb THINGREVIVED_CAA=$M/caa THINGREVIVED_METEO=$M/meteo THINGREVIVED_GEO=$M/geo THINGREVIVED_RADAR=$M/radar THINGREVIVED_MAP=$M/map
export NO_PROXY=127.0.0.1 no_proxy=127.0.0.1
S=0
"${APP:-app/target/debug/thingrevived}" || S=$?
grep -A3 -i "error\|assert" "$T/mock.log" && S=1
exit $S
