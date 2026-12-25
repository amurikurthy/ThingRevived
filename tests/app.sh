#!/bin/sh
# Runs the whole app against the stand-in services and saves its screens. No account, no network.
#   tests/app.sh          the Car Thing by itself, over a tether
#   tests/app.sh phone    through the phone app's own code, with no tether and a link as slow as Bluetooth
set -eu
cd "$(dirname "$0")/.."
MODE=${1:-tether}; OUT=$PWD/out/shots
T=$(mktemp -d)
# an invented Client ID, made here so that none is ever in a tracked file
ID=$(printf 'ab%.0s' 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16)
export NO_PROXY=127.0.0.1 no_proxy=127.0.0.1
if [ "$MODE" = phone ]; then
    OUT=$OUT-phone; M=http://127.0.0.1:8199; APP_PORT=8198
    ANDROID=${BUILD:-$PWD/build}/phone/android.jar # phone/build.sh gets it
    mkdir "$T/java"
    # Android's own JSON, so that the phone's half runs with what it has on a phone
    (cd "$T/java" && jar xf "$ANDROID" org/json)
    javac --release 17 -nowarn -cp "$T/java" -d "$T/java" $(find phone/core phone/test/core -name '*.java')
    CLIENT_ID=$ID java -cp "$T/java" Harness 8190 8191 $M "${RATE:-150000}" 2> "$T/phone.log" & PHONE=$!
    export THINGREVIVED_PHONE=127.0.0.1:8190 THINGREVIVED_PHONE_CONTROL=http://127.0.0.1:8191/ THINGREVIVED_IFACE=none THINGREVIVED_CONFIG=/dev/null
else
    M=http://127.0.0.1:8099; APP_PORT=8098; PHONE=
    printf 'client_id=%s\n' "$ID" > "$T/config.txt"
    export THINGREVIVED_CONFIG="$T/config.txt" THINGREVIVED_PORT=$APP_PORT THINGREVIVED_IFACE=lo
    export THINGREVIVED_ACCOUNTS=$M/acc THINGREVIVED_LRCLIB=$M/lrc THINGREVIVED_MB=$M/mb THINGREVIVED_CAA=$M/caa THINGREVIVED_METEO=$M/meteo THINGREVIVED_GEO=$M/geo THINGREVIVED_MAP=$M/map
fi
mkdir -p "$OUT" "$T/state"
APP_PORT=$APP_PORT python3 tests/mock.py "${M##*:}" 2> "$T/mock.log" & MOCK=$!
trap 'kill $MOCK $PHONE; rm -rf "$T"' EXIT
sleep 1.5
export THINGREVIVED_STATE="$T/state" THINGREVIVED_SHOTS="$OUT" THINGREVIVED_API=$M/api THINGREVIVED_RADAR=$M/radar
S=0
"${APP:-app/target/debug/thingrevived}" || S=$?
grep -A3 -i "error\|assert" "$T/mock.log" && S=1
if [ "$MODE" = phone ]; then grep -A9 -i "exception in" "$T/phone.log" && S=1; fi
exit $S
