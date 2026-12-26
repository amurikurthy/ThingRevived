#!/bin/sh
# Runs the whole app against stand-in services, through the phone app's own code and a link as slow as
# Bluetooth, and saves its screens. No account, no network.   tests/app.sh
# QUICK=1 only does what a finger does on Home, and the four sizes.
# BENCH=1 tests/app.sh counts the work of every screen instead. SIZE=0 to 3 picks the size.
set -eu
cd "$(dirname "$0")/.."
OUT=$PWD/out/shots; T=$(mktemp -d); M=http://127.0.0.1:8199
# an invented Client ID, made here so that none is ever in a tracked file
ID=$(printf 'ab%.0s' 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16)
export NO_PROXY=127.0.0.1 no_proxy=127.0.0.1
ANDROID=${BUILD:-$PWD/build}/phone/android.jar # phone/build.sh gets it
mkdir -p "$OUT" "$T/state" "$T/java"
# Android's own JSON, so that the phone's half runs with what it has on a phone
(cd "$T/java" && jar xf "$ANDROID" org/json)
javac --release 17 -nowarn -cp "$T/java" -d "$T/java" $(find phone/core phone/test/core -name '*.java')
CLIENT_ID=$ID java -cp "$T/java" Harness 8190 8191 $M "${RATE:-150000}" 2> "$T/phone.log" & PHONE=$!
APP_PORT=8198 python3 tests/mock.py 8199 2> "$T/mock.log" & MOCK=$!
trap 'kill $MOCK $PHONE; rm -rf "$T"' EXIT
sleep 1.5
export THINGREVIVED_PHONE=127.0.0.1:8190 THINGREVIVED_PHONE_CONTROL=http://127.0.0.1:8191/ THINGREVIVED_MOCK=$M
export THINGREVIVED_STATE="$T/state" THINGREVIVED_SHOTS="$OUT"
S=0
if [ -n "${BENCH:-}" ]; then
    (cd app && cargo build --release --features bench --target-dir target/bench)
    echo "{\"size\":${SIZE:-2}}" > "$T/state/settings.json"
    RATE=0 app/target/bench/release/thingrevived; exit
fi
"${APP:-app/target/debug/thingrevived}" || S=$?
grep -A3 -i "error\|assert" "$T/mock.log" && S=1
grep -A9 -i "exception in" "$T/phone.log" && S=1
exit $S
