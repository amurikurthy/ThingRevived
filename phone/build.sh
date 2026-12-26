#!/bin/sh
# Builds the phone app. Needs Java 17 or later, and aapt2, zipalign and apksigner (all three are Ubuntu packages).
#   phone/build.sh            makes $BUILD/phone/ThingRevived-<version>.apk
#   CAR=folder phone/build.sh the same, with an update for the Car Thing inside
# KEY is the folder with the signing key. A new one is made if it is empty. Keep it, and keep it out of git:
# Android only updates an app over one that was signed with the same key.
set -eu
cd "$(dirname "$0")"
OUT=${BUILD:-$(pwd)/../build}/phone; KEY=${KEY:-$OUT/key}
mkdir -p "$OUT" "$KEY"; OUT=$(cd "$OUT" && pwd); KEY=$(cd "$KEY" && pwd)
VERSION=$(sed -n 's/.*versionName="\([^"]*\)".*/\1/p' AndroidManifest.xml)
grep -q "^version = \"$VERSION\"" ../app/Cargo.toml || { echo "the app and the Car Thing have different versions" >&2; exit 1; }

get() { # name, SHA-256, address
    [ -f "$OUT/$1" ] || curl -fsSL -o "$OUT/$1" "$3"
    echo "$2  $OUT/$1" | sha256sum -c --quiet
}
MAVEN=https://maven-central.storage-download.googleapis.com/maven2
# Android 16 itself, to compile against, and Google's compiler for it
get android.jar 8b74a0a137330658d2f33f0dc715d42734f74ba8b2d7014fc2e95aa40d3f682d "$MAVEN/org/robolectric/android-all/16-robolectric-13921718/android-all-16-robolectric-13921718.jar"
# Android 13's resources: the oldest version it runs on, and the newest that Ubuntu's aapt2 can read
get resources.jar 6e67dca81d30295e31ee6a28cfb601b6b66aaeaee51a92386ed099a64cea5996 "$MAVEN/org/robolectric/android-all/13-robolectric-9030017/android-all-13-robolectric-9030017.jar"
get r8.jar e93ac1c06e99ae5dbdcc835bd97bae406f2b4140be3daa523ef71e5a548927fc https://storage.googleapis.com/r8-releases/raw/8.9.35/r8.jar

JDK=$(java -XshowSettings:properties -version 2>&1 | sed -n 's/.*java.home = //p')
W=$(mktemp -d "$OUT/work.XXXXXX")
aapt2 compile --dir res -o "$W/res.zip"
# CAR is a folder with the Car Thing's update (car.update and car.json, from tools/update.py), to bring along
set --; [ -z "${CAR:-}" ] || set -- -A "$CAR" -0 update
aapt2 link "$@" -I "$OUT/resources.jar" --manifest AndroidManifest.xml --java "$W/gen" -o "$W/app.apk" "$W/res.zip"
javac -Xlint:all,-serial,-classfile,-options --release 17 -cp "$OUT/android.jar" -d "$W/classes" $(find core app "$W/gen" -name '*.java')
# R8 also drops what isn't used
cat > "$W/keep.txt" <<K
-dontobfuscate
-keep class thing.revived.* { <init>(...); }
-keep class thing.revived.Update\$Done { <init>(...); }
K
java -cp "$OUT/r8.jar" com.android.tools.r8.R8 --release --min-api 33 --lib "$OUT/android.jar" --lib "$JDK" --pg-conf "$W/keep.txt" --output "$W" $(find "$W/classes" -name '*.class')
(cd "$W" && jar uf app.apk classes.dex)
zipalign -f -P 16 4 "$W/app.apk" "$W/aligned.apk" 2>/dev/null || zipalign -f 4 "$W/app.apk" "$W/aligned.apk"

if [ ! -f "$KEY/key.pk8" ]; then
    openssl req -x509 -newkey rsa:4096 -nodes -days 36500 -subj "/CN=ThingRevived" -keyout "$W/key.pem" -out "$KEY/cert.pem" 2>/dev/null
    openssl pkcs8 -topk8 -nocrypt -outform DER -in "$W/key.pem" -out "$KEY/key.pk8"
    chmod 600 "$KEY/key.pk8"
fi
APK="$OUT/ThingRevived-$VERSION.apk"
apksigner sign --key "$KEY/key.pk8" --cert "$KEY/cert.pem" --v1-signing-enabled false --out "$APK" "$W/aligned.apk"
apksigner verify --min-sdk-version 33 "$APK"
rm -r "$W"
ls -l "$APK"
