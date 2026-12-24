#!/bin/bash
# The app, for the Car Thing's processor.
set -euo pipefail
. "$(dirname "$0")/versions.sh"
python3 "$TOP/tools/check_ids.py"
cd "$TOP/app"
cargo build --locked --release --target aarch64-unknown-linux-gnu --target-dir "$BUILD/arm"
install -m 755 "$BUILD/arm/aarch64-unknown-linux-gnu/release/thingrevived" "$BUILD/thingrevived"
