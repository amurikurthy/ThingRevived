# Building ThingRevived

To install it, you need none of this: see [the README](../README.md#install).

## From source

Linux on x86-64, about 15 GB of space, root for the last two steps. Every outside source is pinned in
[`os/scripts/versions.sh`](../os/scripts/versions.sh).

```
sudo apt install build-essential bc bison flex libssl-dev libgnutls28-dev device-tree-compiler \
  gcc-aarch64-linux-gnu golang-go libelf-dev swig python3-dev python3-setuptools debootstrap \
  qemu-user-static rsync mtools dosfstools gdisk u-boot-tools python3-pil libfontconfig1-dev
sudo dpkg --add-architecture arm64   # and install for arm64: libinput-dev libudev-dev libgbm-dev
                                     # libxkbcommon-dev libfontconfig1-dev libdrm-dev libegl-dev
rustup target add aarch64-unknown-linux-gnu
sudo -E os/scripts/build.sh          # or run 20 to 60 one at a time
```

The ZIP lands in `out/`. The phone app needs Java and three small tools, and no Android Studio. Java 17 is enough, and the
releases are built with 21:

```
sudo apt install openjdk-21-jdk-headless aapt zipalign apksigner
phone/build.sh                       # makes build/phone/ThingRevived-….apk
```

It is signed with a key made on your computer the first time. Keep `build/phone/key`: Android only
updates an app over one with the same key.

An update for Car Things comes from the same system, packed for the app. It has to be signed with the secret
half of `os/update-key.pub`. For a project of your own, make a key and put its public half there first:

```
openssl genpkey -algorithm ed25519 -out update.pem
openssl pkey -in update.pem -pubout -outform DER | tail -c 32 | od -An -v -tx1 | tr -d ' \n' > os/update-key.pub
UPDATE_KEY=update.pem BASES=os/update-base.list.gz sudo -E os/scripts/60-image.sh   # out/update
CAR=out/update phone/build.sh                                                     # an app that brings it
```

`BASES` are the lists that this step wrote for earlier versions. Files they all have are left out, which
keeps an update small. Raise the version first, with `tools/version.py`.

## Releases

GitHub makes them from the sources, and nothing is uploaded by hand. When a pull request is merged into `main`,
[release.yml](../.github/workflows/release.yml) builds Linux, the boot loader, Ubuntu's part and both apps, signs the update
and the APK, flashes the ZIP onto a pretend Car Thing and starts it, puts the update onto an older system, and leaves a
draft on the releases page. Publishing the draft is a person's last look. **Actions, release, Run workflow** does the
same without a pull request.

- **The number** is the one in `app/Cargo.toml` if that is later than every release and draft, and else one more than the
  last, so 0.3.6 is followed by 0.3.7. For another step, run `tools/version.py 0.4.0` in the pull request
- **What is new** comes from the part for that version in [What changed](CHANGES.md), or else from the titles of the pull
  requests
- **Who can**: everyone with the right to merge into this repository or to start its workflows. The two keys are secrets of
  the environment **release**, `UPDATE_KEY` and `APK_KEY`, which only `main` can use. A pull request gets its checks
  without them, and changes to the build are tried with throwaway keys ([system.yml](../.github/workflows/system.yml))

Merging is what lets code run beside the keys, so read a pull request to the end first, most of all in `.github`, `os`,
`tools` and `phone/build.sh`. A fork needs keys of its own, and its own `os/update-key.pub` and `phone/release.crt`.

Ubuntu's packages come from its archive as it was at the moment that `os/scripts/versions.sh` names. A later moment
brings its fixes, and makes the update for the phone app that much bigger.

## Testing

```
cd app && cargo test                             # protocol, parsing, timing and settings
cargo build --features shots && ../tests/app.sh  # every screen, through the phone app's code, against stand-ins
BENCH=1 tests/app.sh                             # what each screen asks of the processor and the graphics chip
phone/test.sh                                    # the phone app itself on Android 16's code
tests/terbium/check.sh out/ThingRevived-*.zip    # Terbium's own code opens and "flashes" the ZIP
tests/emulator.py FLASHED.img OUT_DIR            # starts the flashed image in QEMU
tests/phone/run.sh …                             # the same image, paired with a pretend phone that has the app
```

`tests/mock.py` stands in for Spotify, the lyrics, cover and weather services, with invented music.
`tests/app.sh` saves every screen to `out/shots`.

## How it is put together

| Folder | What is in it |
|---|---|
| `app/ui` | Every screen, in Slint |
| `app/src/app.rs` | State and behaviour. Runs on the drawing thread and never waits |
| `app/src/kms.rs`, `pace.rs`, `touch.rs` | Drawing to the panel, when to draw, and fingers |
| `app/src/link.rs`, `app/src/bt` | The link to the phone app, pairing, song details (AVRCP) and remote keys (HID) |
| `app/src/{art,lyrics,weather}.rs` | Covers, LRCLIB lyrics, Open-Meteo |
| `app/src/update.rs`, `tools/update.py` | Taking an update in, and making one |
| `phone/core` | The half of the link that asks Spotify and the others. Plain Java, so tests run it without a phone |
| `phone/app` | The Android app around it: connection, permissions, player, calls, notifications, and updates of the app itself |
| `os/kernel` | Linux 7.0.2 patches, device tree and options |
| `os/rootfs` | Files laid over a cut-down Ubuntu 24.04 |
| `os/scripts` | The build, one step per file |
| `tools` | Packing, updates, and the check that keeps IDs out of git |
| `docs` | These pages, and the return page for the Spotify sign-in |

## Speed

There is no browser and no desktop underneath. The app draws straight to the panel through the
open-source driver for the Mali-G31 (Panfrost, OpenGL ES, page flips timed to the screen).

The panel shows 60 pictures a second. That is its one fixed mode, set by the clock its controller is given, so more can be
drawn but not shown. While something moves, the app aims to draw two for each one the panel shows, the second with newer
knob and touch input, and the panel gets the newest that is finished. That is for a quicker feel. There is no switch for it.
When the first took so long that there is no time for a second, that refresh goes without one.

On the real Car Thing this came to between 56 and 115 drawings a second, depending on the movement, with 2 late pictures in one
run through all screens and 10 in another. That was 0.3.1, and no version since has been measured there.
[All the numbers](TESTED.md#on-a-real-car-thing-version-031)

- The panel is mounted sideways. The app draws upright and turns the finished picture once, because
  the drawing library works out every letter from its outline again when it draws at an angle
- What slides is drawn once and then moved: pages, the player, the lyrics, the keyboard and quick settings
- Network, picture decoding and storage never run on the drawing thread
- Presses change the screen first and are sent second
- Covers arrive at the exact size they are drawn, with corners already cut, so each is one plain
  textured rectangle, and each is copied to the graphics chip once
- Shelves and lists only have the parts that are on screen, and use them again as they move
- On Home a finger is held back until it is clear whether it means the shelf or the page, and only that one
  hears of it. A finger that went anywhere is never a press
- When several new cards come into view at once, only as many are drawn as there is time for, and the others
  in the next pictures
- The processor and the graphics chip stay at full speed, so the first movement does not wait for them
- Hidden pages are not drawn; the seek bar redraws only when it moves a whole pixel

`echo all > /run/thingrevived/tour` over the [USB login](USB.md) goes through every screen by itself and
writes down how each was drawn.

These are the goals it is built toward, not results:

| Goal | Value |
|---|---|
| Animations | 60 frames per second, under 1 in 100 late |
| Knob or touch to picture | under 50 ms |
| Power to first screen | under 12 s |
| App memory | under 120 MB |

## Keeping IDs out

`tools/check_ids.py` stops a commit, a push, the build and CI if a Spotify ID or token is in any
tracked file. Turn the hooks on once per clone with `git config core.hooksPath .githooks`. `--zip FILE` looks
through a ZIP or an APK before it is published.
