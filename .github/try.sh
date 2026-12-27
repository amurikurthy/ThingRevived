#!/bin/bash
# Tries what package.sh made: try.sh FILES, with the program for tests/update.sh in got/
set -euo pipefail
sudo apt-get update -qq && sudo apt-get install -y -qq qemu-system-arm mtools u-boot-tools rsync python3-pil libfontconfig1 libinput10 libgbm1 libxkbcommon0 libegl1
chmod +x got/try-update
tests/release.sh "$1" "$1/base.list.gz" got/try-update
