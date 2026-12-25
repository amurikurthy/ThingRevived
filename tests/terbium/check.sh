#!/bin/sh
# Opens the ZIP with Terbium's own code, then walks its flashing steps against a pretend device.
# usage: [OVER=used-disk.img] check.sh ThingRevived-….zip
set -eu
ZIP=$(realpath "$1"); HERE=$(cd "$(dirname "$0")" && pwd)
W=${TERBIUM_WORK:-/var/tmp/thingrevived-terbium}; REV=419da73c8f6f9103e52fa64bf64db7408522c183
mkdir -p "$W"; cd "$W"
if [ ! -d terbium ]; then
  git init -q terbium; git -C terbium fetch -q --depth 1 https://github.com/addidotlol/terbium $REV; git -C terbium checkout -q FETCH_HEAD
fi
[ -d node_modules/libsuperbird ] || { [ -f package.json ] || npm init -y > /dev/null; npm install --silent --ignore-scripts libsuperbird@0.3.2 esbuild@0.25.0; }
[ -x node_modules/.bin/esbuild ] && node node_modules/esbuild/install.js 2>/dev/null || true
NODE_PATH="$W/node_modules" node_modules/.bin/esbuild "$HERE/check.ts" --bundle --platform=node --format=esm --alias:\$lib="$W/terbium/src/lib" --outfile="$W/check.mjs" --log-level=error
node "$W/check.mjs" "$ZIP"
