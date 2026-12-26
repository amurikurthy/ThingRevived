#!/bin/sh
# Installs good and bad updates into a pretend system, with a key made here, and starts them.
set -eu
cd "$(dirname "$0")/.."
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
export THINGREVIVED_TEST_ROOT="$T"
L=$T/usr/lib/thingrevived; S=$T/var/lib/thingrevived; N=$S/update.new
mkdir -p "$L" "$S" "$T/usr/bin"
cp os/rootfs/usr/lib/thingrevived/update os/rootfs/usr/lib/thingrevived/start "$L/"; chmod 755 "$L/update" "$L/start"
openssl genpkey -algorithm ed25519 -out "$T/key" 2>/dev/null; openssl pkey -in "$T/key" -pubout -out "$L/update.pub"
openssl genpkey -algorithm ed25519 -out "$T/other" 2>/dev/null
echo 0.3.0 > "$L/version"
printf '#!/bin/sh\necho built-in\n' > "$T/usr/bin/thingrevived"; chmod 755 "$T/usr/bin/thingrevived"
F=0
is() { if [ "$2" = "$3" ]; then echo "ok      $1"; else echo "FAILED  $1: $2, not $3"; F=1; fi; }
make() { # version key [what it prints]
    rm -rf "$N"; mkdir -p "$N"
    printf '#!/bin/sh\necho "%s"\n' "${3:-update $1}" > "$T/app"
    THINGREVIVED_UPDATE_KEY="$2" tools/sign_update.sh "$T/app" "$1" "$N"
}
install() { "$L/update" install || true; }
start() { "$L/start" 2>/dev/null; }
good() { rm -f "$S/update/tries"; } # what the app does after a while

is "with no update the built-in one starts" "$(start)" "built-in"
make 0.3.1 "$T/key"; is "a good one is kept" "$(install)" ok
is "and starts" "$(start)" "update 0.3.1"; good
make 0.3.2 "$T/other"; is "another key is refused" "$(install)" "not signed by this project"
is "and the one before stays" "$(start)" "update 0.3.1"; good
make 0.3.2 "$T/key"; sed -i 's/0.3.2/0.3.9/' "$N/app.txt"; is "a changed list is refused" "$(install)" "not signed by this project"
make 0.3.2 "$T/key"; printf x | gzip > "$N/app.gz"; is "another app is refused" "$(install)" "not complete"
make 0.3.2 "$T/key"; head -c 40 "$N/app.gz" > "$N/half"; mv "$N/half" "$N/app.gz"; is "half an app is refused" "$(install)" "not complete"
make 0.3.2 "$T/key"; sed 's/update/updaXe/' "$T/app" | gzip > "$N/app.gz"; is "a damaged app is refused" "$(install)" damaged
make 0.3.0 "$T/key"; is "the same version is refused" "$(install)" "not newer than the built-in one"
make 0.2.9 "$T/key"; is "an older one is refused" "$(install)" "not newer than the built-in one"
make 0.10.0 "$T/key"; is "ten comes after three" "$(install)" ok
is "try 1" "$(start)" "update 0.10.0"; is "try 2" "$(start)" "update 0.10.0"; is "try 3" "$(start)" "update 0.10.0"
is "then the built-in one comes back" "$(start)" "built-in"; is "and stays" "$(start)" "built-in"
make 0.10.1 "$T/key"; is "a later one gets its own tries" "$(install) $(start)" "ok update 0.10.1"; good
echo junk > "$S/update/tries"; is "an unreadable count is not trusted" "$(start)" "built-in"; good
echo 0.11.0 > "$L/version"; is "flashing a newer system wins" "$(start)" "built-in"; echo 0.3.0 > "$L/version"
is "the update is still there after" "$(start)" "update 0.10.1"; good
echo x >> "$S/update/app"; is "damage on the storage is noticed" "$(start)" "built-in"
exit $F
