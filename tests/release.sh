#!/bin/bash
# What a release has to pass before anyone sees it: tests/release.sh FOLDER BASE.list.gz PROGRAM
# FOLDER is what os/scripts/70-release.sh made, and the other two are for tests/update.sh.
set -euo pipefail
cd "$(dirname "$0")/.."
(cd "$1" && sha256sum -c SHA256SUMS)
sudo tests/update.sh "$1"/ThingRevived-*.zip "$1"/ThingRevived-*.apk "$2" "$3"
tests/terbium/check.sh "$1"/ThingRevived-*.zip
S=$(mktemp); printf 'until renderer: 400\nwait 20\nshot first\n' > "$S"
python3 tests/emulator.py /var/tmp/thingrevived-terbium/flashed.img out/start --script "$S"
