#!/bin/bash
# Updates the phone app on a real Android, from 0.3.6 on, and says what Android asks for on the way.
# Wants an emulator that has started, and what phone/build.sh needs. The versions here are built from copies that ask
# this computer for releases in place of GitHub, and are signed with keys made for this run.
set -euo pipefail
cd "$(dirname "$0")/.."
export BUILD=${BUILD:-$PWD/build} JAVA_TOOL_OPTIONS=
T=$(mktemp -d); W=$T/web; P=${PORT:-8123}; LATEST=$W/repos/amurikurthy/ThingRevived/releases/latest
mkdir -p "$(dirname "$LATEST")"

build() { # version, key, commit or nothing for the files as they are
    local d=$T/$1; mkdir -p "$d"
    if [ -n "${3:-}" ]; then git archive "$3" phone app/Cargo.toml | tar -x -C "$d"; else mkdir "$d/app"; cp -r phone "$d/"; cp app/Cargo.toml "$d/app/"; fi
    sed -i "s|\"https://api.github.com\"|\"http://10.0.2.2:$P\"|; s|\"https://github.com/amurikurthy/ThingRevived/releases/download/\"|\"http://10.0.2.2:$P/\"|" "$d/phone/core/thing/revived/core/Release.java"
    sed -i "s|usesCleartextTraffic=\"false\"|usesCleartextTraffic=\"true\"|; s|versionCode=\"[0-9]*\" android:versionName=\"[^\"]*\"|versionCode=\"9000${1##*.}\" android:versionName=\"$1\"|" "$d/phone/AndroidManifest.xml"
    sed -i "s|^version = \".*\"|version = \"$1\"|" "$d/app/Cargo.toml"
    KEY=$T/key-$2 "$d/phone/build.sh" > "$T/$1.log" 2>&1 || { cat "$T/$1.log"; exit 1; }
    mv "$BUILD/phone/ThingRevived-$1.apk" "$W/$1.apk"
}
offer() { echo "{\"tag_name\":\"v$1\",\"assets\":[{\"name\":\"$1.apk\",\"size\":$(stat -c %s "$W/$1.apk"),\"digest\":\"sha256:$(sha256sum "$W/$1.apk" | cut -d' ' -f1)\",\"browser_download_url\":\"http://10.0.2.2:$P/$1.apk\"}]}" > "$LATEST"; echo "== $1 is out"; }
here() { adb shell dumpsys package thing.revived | sed -n 's/.*versionName=//p' | head -1 | tr -d '\r'; }
front() { adb shell dumpsys activity activities | grep -m1 -E "topResumedActivity|mResumedActivity" || true; }
fail() { echo "FAILED: $1"; front; adb shell dumpsys jobscheduler thing.revived | grep -E "JOB #|Pending|Unsatisfied|run_job" | head; adb logcat -d | grep -E " ThingRevived|PackageInstaller|E AndroidRuntime" | grep -v Timing | cut -c1-250 | tail -30; exit 1; }
becomes() { for _ in $(seq "${2:-45}"); do [ "$(here)" = "$1" ] && return; sleep 1; done; fail "still at $(here), not $1"; }
stays() { sleep "${2:-12}"; [ "$(here)" = "$1" ] || fail "went to $(here), but had to stay at $1"; }
notified() { adb shell dumpsys notification --noredact | grep "$1 is ready" > /dev/null; }
job() { adb shell cmd jobscheduler run -f thing.revived "$1"; }
open() { adb shell am start -W -n thing.revived/.MainActivity > /dev/null; sleep 3; }
home() { adb shell input keyevent HOME; sleep 2; }
# every text on the screen with its middle: x y text
texts() {
    # it gives up while something still moves
    for _ in 1 2 3 4 5; do adb shell "rm -f /sdcard/ui.xml; uiautomator dump /sdcard/ui.xml" 2>&1 | grep "dumped to" > /dev/null && break; sleep 1; done
    adb shell cat /sdcard/ui.xml | python3 -c '
import re, sys, xml.etree.ElementTree as E
for n in E.fromstring(sys.stdin.read()).iter("node"):
    b = list(map(int, re.findall(r"\d+", n.get("bounds"))))
    if n.get("text"): print((b[0] + b[2]) // 2, (b[1] + b[3]) // 2, n.get("text"))'
}
tap() { local at; at=$(texts | awk -v t="$1" '{x = $1; y = $2; sub(/^[0-9]+ [0-9]+ /, "")} tolower($0) == tolower(t) {print x, y; exit}'); [ -n "$at" ] || return 1; echo "   tap: $1"; adb shell input tap $at; sleep 3; }

build 0.90.0 ours v0.3.6 # as it is on phones now
all=(); for v in 0.90.1 0.90.2 0.90.4 0.90.5 0.90.6; do build $v ours & all+=($!); done
build 0.90.3 other & all+=($!)
for b in "${all[@]}"; do wait "$b"; done
python3 -m http.server --directory "$W" "$P" > "$T/web.log" 2>&1 & WEB=$!
trap 'kill $WEB; rm -rf "$T"' EXIT
got() { grep -c "GET /$1.apk" "$T/web.log" || true; }

echo "Android $(adb shell getprop ro.build.version.release)"
adb install -r "$W/0.90.0.apk" > /dev/null
adb shell pm grant thing.revived android.permission.POST_NOTIFICATIONS

echo "== From 0.3.6, with its own updater"
offer 0.90.1
open; tap "Update this app" || { home; sleep 5; open; tap "Update this app"; } || { texts; fail "no button"; }
sleep 5
for _ in 1 2 3 4 5 6; do
    [ "$(here)" = 0.90.1 ] && break
    echo "   Android shows: $(texts | cut -d' ' -f3- | paste -sd'|')"
    if tap "Allow from this source"; then
        sleep 3 # it goes back to its question by itself
        ! texts | grep "Allow from this source" > /dev/null || { adb shell input keyevent BACK; sleep 3; }
    else tap Settings || tap Update || tap "Update anyway" || sleep 3
    fi
done
becomes 0.90.1
sleep 35 # Android lets an app do this without asking once in 30 seconds

echo "== By itself: not while the app is open, then without a tap"
offer 0.90.2; open; job 1; stays 0.90.1; [ "$(got 0.90.2)" = 1 ] || fail "fetched $(got 0.90.2) times"
home; adb logcat -c; job 2; becomes 0.90.2
front | grep -i packageinstaller > /dev/null && fail "Android asked"
[ "$(got 0.90.2)" = 1 ] || fail "fetched it again"
sleep 3; adb shell pidof thing.revived > /dev/null || fail "it didn't start again"
adb shell dumpsys jobscheduler thing.revived | grep "thing.revived/.Updater" > /dev/null || fail "it will not look again"
notified 0.90.2 && fail "it left a notification"
sleep 32

echo "== Signed with another key: Android refuses it, and it isn't tried again"
offer 0.90.3; job 1; stays 0.90.2 5; job 1; stays 0.90.2 3; [ "$(got 0.90.3)" = 1 ] || fail "fetched $(got 0.90.3) times"

echo "== Android wants a tap, as it does for a second try within 30 seconds: a notification, and nothing opens"
offer 0.90.4; job 1
for _ in $(seq 20); do notified 0.90.4 && break; sleep 0.5; done; notified 0.90.4 || fail "no notification"
front | grep -i packageinstaller > /dev/null && fail "Android's question came up by itself"
stays 0.90.2 3; adb shell cmd statusbar expand-notifications; sleep 2
tap "ThingRevived 0.90.4 is ready" || { texts; fail "it isn't among the notifications"; }
tap Update || { texts; fail "it doesn't lead to Android's question"; }
becomes 0.90.4; home; notified 0.90.4 && fail "the notification stayed"
sleep 32

echo "== The button in the app"
adb shell am force-stop thing.revived
offer 0.90.5; open; tap "Update this app" || { home; sleep 5; open; tap "Update this app"; } || { texts; fail "no button"; }
becomes 0.90.5 30
front | grep -i packageinstaller > /dev/null && fail "Android asked"
sleep 32

echo "== And the next one by itself again"
home; offer 0.90.6; job 1; becomes 0.90.6
echo "All passed on Android $(adb shell getprop ro.build.version.release)"
