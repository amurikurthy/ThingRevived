#!/bin/bash
# Everything, in order. Needs Linux, root for the last two steps, and about 15 GB of space.
set -euo pipefail
D=$(cd "$(dirname "$0")" && pwd)
"$D/20-kernel.sh"; "$D/30-boot.sh"; "$D/40-app.sh"; "$D/50-rootfs.sh"; "$D/60-image.sh"
