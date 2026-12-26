#!/bin/sh
# Runs the phone app's own classes on Android 16's code with Robolectric, and saves its screens to out/phone.
# Run phone/build.sh first. Fetches about 400 MB the first time, each file checked against test/jars.txt.
set -eu
cd "$(dirname "$0")"
OUT=${BUILD:-$(pwd)/../build}/phone; J=$OUT/test-jars; SHOTS=$(pwd)/../out/phone
mkdir -p "$J" "$SHOTS"; OUT=$(cd "$OUT" && pwd); J=$OUT/test-jars
while read -r sum at; do
    f=$J/${at##*/}
    [ -f "$f" ] || curl -fsSL -o "$f" "https://maven-central.storage-download.googleapis.com/maven2/$at"
    echo "$sum  $f" | sha256sum -c --quiet
done < test/jars.txt
W=$(mktemp -d "$OUT/test.XXXXXX"); mkdir -p "$W/classes/com/android/tools"
aapt2 compile --dir res -o "$W/res.zip"
aapt2 link -I "$OUT/resources.jar" --manifest AndroidManifest.xml --java "$W/gen" -o "$W/res.apk" "$W/res.zip"
printf 'android_custom_package=thing.revived\nandroid_merged_manifest=%s\nandroid_resource_apk=%s\n' "$(pwd)/AndroidManifest.xml" "$W/res.apk" > "$W/classes/com/android/tools/test_config.properties"
CP=$(ls "$J"/*.jar | grep -v android-all | tr '\n' ':')$OUT/android.jar
# test/stubs has the few names of androidx.test that Robolectric calls: that library is not on Maven Central
javac -nowarn --release 17 -cp "$CP" -d "$W/classes" $(find core app test/android test/stubs "$W/gen" -name '*.java')
S=0; java --add-opens java.base/java.io=ALL-UNNAMED -Drobolectric.offline=true -Drobolectric.dependency.dir="$J" -Dshots="$SHOTS" -cp "$W/classes:$CP" org.junit.runner.JUnitCore thing.revived.AppTest || S=$?
rm -r "$W"
exit $S
