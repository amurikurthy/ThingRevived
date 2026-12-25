# ThingRevived

A fast music screen for the Spotify Car Thing (superbird), with a small Android app that brings it
your Spotify library, lyrics, weather, calls and the notifications you choose. The two talk over
Bluetooth. No tethering, no computer, and no account but your own.

**State: 0.2, early.** Version 0.1.0 ran on a real Car Thing. The phone app is new in 0.2 and has only
been tested in emulators. See [What is tested](#what-is-tested) before you flash.

| Home | Player | Lyrics |
|---|---|---|
| ![Home](docs/screens/home.png) | ![Player](docs/screens/player.png) | ![Lyrics](docs/screens/lyrics.png) |

| Weather | A call comes in | The phone app |
|---|---|---|
| ![Weather](docs/screens/weather.png) | ![A call](docs/screens/call.png) | <img src="docs/screens/phone-app.png" width="200" alt="The phone app"> |

## What it does

- **Home** with what you played lately, playlists, albums, top artists and the artists you follow
- **Library**, **search**, album, playlist and artist pages
- **Player** with cover, title, artist, seek, play, back, forward, shuffle, loop, like, queue and
  "play on" for your speakers and computers
- **Synced lyrics**, with timing you can nudge by 0.1 s for one song or for all of them
- **Weather** with an hourly and five-day forecast, and a rain radar of the last two hours
- **Any player on the phone**, such as YouTube Music or a podcast app: title, cover, lyrics, play, skip
  and seek
- **Calls and notifications** as a small card on top, from the apps you pick. The screen under it stays
  in use, and Back puts it away
- **A bar on top** with the time, the weather, and whether your phone is there, online and charged
- **Quick settings**: pull down from the top, or hold the button on top, for brightness, sleep timer,
  play and pause
- **Everything from the knob**: turn to move, press to choose. Hold it on the player to reach every
  button there. In Settings, press a row, turn to change it, press again to leave
- Large text and buttons, with nothing to tap behind the knob, and a keyboard that slides up below it
- Four preset buttons: hold one to save what is playing, or let it open a page or control playback
- Six accent colors, a clock screen, automatic brightness, and a frame rate readout and test

Without the app or a Spotify link it still works as a Bluetooth screen: song, artist, position, play,
pause, skip and volume for whatever your phone is playing.

## Setting up

The short version of all this is in [docs/INSTALL.md](docs/INSTALL.md).

You need the two files of the same version: `ThingRevived-….apk` for the phone (Android 13 or later) and
the ZIP for the Car Thing. [Build both](#building) yourself, or use the pair you were given.

1. **Install the app.** Open the APK on the phone. Android asks to allow installs from the app you opened
   it with, and Play Protect may warn that it doesn't know the developer.
2. **Flash the Car Thing**, as [below](#flashing), and give it power.
3. In the app, press **Connect the Car Thing**, allow what Android asks, and pick ThingRevived. If both
   show a number, check that it is the same.
4. Press **Link Spotify**. A browser opens Spotify's own page. Tap Agree.
5. Under **Permissions** in the app, press **Fix** beside whatever isn't on. For notification access,
   Android first says it is a **restricted setting**, because the app isn't from a store. Close that
   message, open **App info**, tap the three dots at the top, choose **Allow restricted settings**, and
   press Fix again.
6. Under **On the Car Thing**, choose which apps may pop up. At first only your text messages do.

From then on it connects by itself when the Car Thing gets power, also after the phone restarts.

### What the app may do, and why

| Permission | For | Without it |
|---|---|---|
| Nearby devices | Talking to the Car Thing | Nothing works |
| Notification access (a switch in Settings) | The song on in any app, calls, and pop-ups | Spotify still works, but controls answer slower, and the rest is missing |
| Phone calls | Answering and hanging up. It can't place calls or see your call list | You see who calls, and answer on the phone |
| Notifications | The quiet note Android wants while an app stays connected | It still works |
| Companion device (you pick the Car Thing from Android's list) | Starting by itself | Open the app to connect |
| Given at install: internet, running while connected, starting after a restart | Spotify, covers, lyrics, weather, and staying connected | |

It never asks for location, contacts, messages, the call list, files or the microphone. What your
notifications say goes to the Car Thing and nowhere else, and is never saved or logged. Android itself
hides sign-in codes from apps like this one.

The app is not an internet connection for the Car Thing. It answers a fixed list of questions, such as
"this album" or "the weather here" ([the list](docs/PLAN.md#the-link)), and makes those requests itself.

### Each person uses their own Spotify app ID

Spotify requires an app ID for its official sign-in, and gives a personal app five users at most, so
no shared ID can ship here. You need this once. Spotify asks that the app's owner has Premium.

1. Open [developer.spotify.com/dashboard](https://developer.spotify.com/dashboard) and create an app.
2. Tick **Web API** and add this redirect URI exactly: `https://amurikurthy.github.io/ThingRevived/`
3. Copy its Client ID into the phone app. The client secret is not needed, so leave it where it is.

If you typed the ID on an earlier version, the app takes it over from the Car Thing, and you only
approve once more. The return page only passes the answer back to the app on the same phone. It works with
anyone's ID, stores nothing and holds none ([source](docs/index.html)). Spotify ends sign-ins after six
months, and the app then asks again.

### Without the app

**Settings, Bluetooth tethering** on the Car Thing brings back the way of 0.1, for a phone that can't
have the app: the Car Thing goes online through the phone's tethering, and links with a QR code. Pop-ups
and calls need the app.

## Flashing

**Read this first.** The first flash replaces everything on the Car Thing. Going from one version of
ThingRevived to the next needs only step 3, and keeps your phone and settings.

### 1. Make a backup of what is on it now

Terbium writes but does not make backups, so this step uses
[superbird-tool](https://github.com/thinglabsoss/superbird-tool), run from its folder on a computer
that has Python. Its page covers the USB driver that Windows needs.

1. Hold preset buttons 1 and 4 while plugging the Car Thing into the computer. The screen stays dark.
2. Run `python3 superbird_tool.py --burn_mode`, then read the whole device into a folder:
   `python3 superbird_tool.py --dump_device backup`
3. Keep that folder somewhere safe. It holds your own device's data and cannot be made again later.

### 2. Know the way back

- [Terbium](https://terbium.app) offers **Factory Reset to Spotify** in its firmware list. It puts
  back the original boot loader, partition table and system.
- Or restore your own backup: `python3 superbird_tool.py --restore_device backup`

### 3. Flash ThingRevived

1. Unplug the Car Thing. Hold buttons 1 and 4 and plug it in again.
2. In Terbium (Chrome or Edge), connect it, choose the ThingRevived ZIP as your own file and start.
   Use a port on the computer itself, not a hub, and leave the cable alone until it says it is done.
3. Unplug it, plug it into power without holding anything, and follow the screen.

**What could leave it unable to start:** the second and third steps in the ZIP write the boot loader
to both boot partitions. If the cable is pulled there, the screen may stay dark. Buttons 1 and 4
should still bring up the USB mode, because that mode is built into the chip, and then you can flash
again or go back to stock. The projects this builds on describe it that way.

Once it runs, **Settings, Flashing mode** restarts straight into the USB mode, with no buttons.

## Building

Linux on x86-64, about 15 GB of space, root for the last two steps. Every outside source is pinned in
[`os/scripts/versions.sh`](os/scripts/versions.sh).

```
sudo apt install build-essential bc bison flex libssl-dev libgnutls28-dev device-tree-compiler \
  gcc-aarch64-linux-gnu golang-go debootstrap qemu-user-static rsync mtools dosfstools gdisk \
  u-boot-tools python3-pil libfontconfig1-dev
sudo dpkg --add-architecture arm64   # and install for arm64: libinput-dev libudev-dev libgbm-dev
                                     # libxkbcommon-dev libfontconfig1-dev libdrm-dev libegl-dev
rustup target add aarch64-unknown-linux-gnu
sudo -E os/scripts/build.sh          # or run 20 to 60 one at a time
```

The ZIP lands in `out/`. The phone app needs only Java 17 and three small tools, and no Android Studio:

```
sudo apt install openjdk-21-jdk-headless aapt zipalign apksigner
phone/build.sh                       # makes build/phone/ThingRevived-….apk
```

It is signed with a key made on your computer the first time. Keep `build/phone/key`: Android only
updates an app over one with the same key.

## Testing

```
cd app && cargo test                             # protocol, parsing, timing and settings
cargo build --features shots && ../tests/app.sh  # the Car Thing's side against stand-in services
tests/app.sh phone                               # the same through the phone app's code, with no tether
phone/test.sh                                    # the phone app itself on Android 16's code
tests/terbium/check.sh out/ThingRevived-*.zip    # Terbium's own code opens and "flashes" the ZIP
tests/emulator.py FLASHED.img OUT_DIR            # starts the flashed image in QEMU
tests/phone/run.sh …                             # the same image, paired with a pretend phone (APP=1: with the app)
```

`tests/mock.py` stands in for Spotify, the lyrics, cover and weather services, with invented music.
`tests/app.sh` saves every screen to `out/shots`.

## How it is put together

| Folder | What is in it |
|---|---|
| `app/ui` | Every screen, in Slint |
| `app/src/app.rs` | State and behaviour. Runs on the drawing thread and never waits |
| `app/src/spotify` | Official sign-in (PKCE, no secret) and Web API |
| `app/src/link.rs`, `app/src/bt` | The link to the phone app, pairing, song details (AVRCP), remote keys (HID) and tethering |
| `app/src/{art,lyrics,weather,radar}.rs` | Covers, LRCLIB lyrics, Open-Meteo, RainViewer |
| `phone/core` | The half of the link that asks Spotify and the others. Plain Java, so tests run it without a phone |
| `phone/app` | The Android app around it: connection, permissions, player, calls and notifications |
| `os/kernel` | Linux 7.0.2 patches, device tree and options |
| `os/rootfs` | Files laid over a cut-down Ubuntu 24.04 |
| `os/scripts` | The build, one step per file |
| `tools` | Packing, personal builds, and the check that keeps IDs out of git |
| `docs` | The sign-in return page |

### Speed

There is no browser and no desktop underneath. The app draws straight to the panel through the
open-source driver for the Mali-G31 (Panfrost, OpenGL ES, page flips timed to the screen).

The panel shows 60 pictures a second. While something moves, the app draws up to 120: two for each
one the panel shows, the second with newer knob and touch input, and the panel gets the newest that
is finished. That is for a quicker feel, not for more pictures. If the chip can't keep up, it goes
back to 60 by itself. **Settings, Draw at 120** turns it off.

- The panel is mounted sideways. The app draws upright and turns the finished picture once, because
  the drawing library works out every letter from its outline again when it draws at an angle
- Network, picture decoding and storage never run on the drawing thread
- Presses change the screen first and are sent second
- Covers arrive at the exact size they are drawn, with corners already cut, so each is one plain
  textured rectangle
- Long lists only build the rows on screen; the next songs' covers are fetched ahead
- The graphics chip stays at full speed, so the first movement does not wait for it to wake up
- Hidden pages are not drawn; the seek bar redraws only when it moves a whole pixel

**Settings, Frame rate readout** shows pictures drawn and shown a second, late ones, the time from
knob to picture, and what the processor, covers and graphics chip each take. **Frame rate test**
scrolls the Library and turns pages at 60, then at 120, and shows both. The aims are below. None has
been measured on a Car Thing.

| Aim | Value |
|---|---|
| Animations | 60 frames per second, under 1 in 100 late |
| Knob or touch to picture | under 50 ms |
| Power to first screen | under 12 s |
| App memory | under 120 MB |

## What is tested

See [docs/TESTED.md](docs/TESTED.md).

## Limits worth knowing

- **Lyrics follow the phone.** Spotify's rules do not let its data be combined with another lyrics
  service, so lyrics are looked up only from the song details the phone's own player gives.
- **The phone app is for Android.** An iPhone can be used with tethering, as before.
- **Sound never plays through the Car Thing.** It has no speaker.
- **Playlists made by Spotify**, such as Discover Weekly or an artist's radio, don't show apps their
  songs. Play and Shuffle work, and the page then lists what is playing and what comes next.
- **Artist pages show albums**, because Spotify removed top songs for apps.
- **The radar shows what has fallen**, not a forecast: RainViewer's free service covers the last two
  hours. It is for personal use, and its map comes from OpenStreetMap.
- **No voice control.** Spotify's rules for apps do not allow it.
- **Play, skip and volume go out as a Bluetooth remote** when Spotify is not linked. They reached a
  pretend phone; no real phone has been tried.
- iPhones only allow Bluetooth tethering if the carrier plan includes Personal Hotspot.

## Keeping IDs out

`tools/check_ids.py` stops a commit, a push, the build and CI if a Spotify ID or token is in any
tracked file. Turn the hooks on once per clone with `git config core.hooksPath .githooks`. Its
`--release` mode refuses personal ZIPs, and also this project's own flashable ZIP, because that holds
two files that are not ours to publish: Amlogic's first-stage boot loader with a signature bundle
from Spotify's firmware, and Broadcom's Bluetooth firmware. The build fetches both on your computer.

## Licence

GPL-3.0. Built on work by others; see [NOTICE.md](NOTICE.md). Not made, approved or supported by
Spotify.
