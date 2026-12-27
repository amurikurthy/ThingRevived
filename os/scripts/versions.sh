# Every outside source, pinned. Read by the other scripts.
LINUX_URL=https://github.com/gregkh/linux
LINUX_TAG=v7.0.2
LINUX_REV=bff90486aa66dbad83a0777f3c17e34fcf26a3e5
UBOOT_URL=https://github.com/ThingLabsOSS/superbird-uboot
UBOOT_REV=89aaad01944b8f9c3962b6a5695b453e5d5e1bb7
FIPTOOLS_URL=https://github.com/ThingLabsOSS/superbird-fip-tools
FIPTOOLS_REV=b1992a16cc9aa393920b701d1d39c3fedfb68d8d
META_URL=https://github.com/JoeyEamigh/yocto-superbird
META_REV=6c72b0afe0c461f5e14b6256d949737f32d74055
# the system that 70-release.sh puts a new app into: the last one that was built whole and tried
SYSTEM_URL=https://github.com/amurikurthy/ThingRevived/releases/download/v0.3.6/ThingRevived-0.3.6-terbium.zip
SYSTEM_SHA256=36fc903a05d8287dd49fcf6c889cadb27b744c853c8c4f2f47d1d5e33cc71849
BUILD=${BUILD:-/var/tmp/thingrevived}
TOP=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
CROSS_COMPILE=aarch64-linux-gnu-
JOBS=${JOBS:-$(nproc)}
mkdir -p "$BUILD"
fetch() { # url rev dir [ref]
  [ -d "$3/.git" ] && return
  git init -q "$3"; git -C "$3" remote add origin "$1"
  git -C "$3" fetch -q --depth 1 origin "${4:-$2}"; git -C "$3" checkout -q FETCH_HEAD
  [ "$(git -C "$3" rev-parse HEAD)" = "$2" ] || { echo "$1 is not at $2" >&2; exit 1; }
}
