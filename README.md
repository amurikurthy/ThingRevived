# ThingRevived

A fast, standalone music screen for the Spotify Car Thing (superbird). It gets online through your
phone's Bluetooth tethering, so there is no companion app and nothing to keep running on a computer.

**State: 0.1, early.** Version 0.1.0 runs on a real Car Thing with a real phone and Spotify account.
Each version is tested in an emulator first. See [What is tested](#what-is-tested) before you flash.

| Home | Player | Lyrics |
|---|---|---|
| ![Home](docs/screens/home.png) | ![Player](docs/screens/player.png) | ![Lyrics](docs/screens/lyrics.png) |

## What it does

- **Home** with what you played lately, playlists, albums, top artists and the artists you follow
- **Library**, **search**, album, playlist and artist pages
- **Player** with cover, title, artist, seek, play, back, forward, shuffle, loop, like, queue and
  "play on" for your speakers and computers
- **Synced lyrics**, with timing you can nudge by 0.1 s for one song or for all of them
- **Weather** with an hourly and five-day forecast, and a rain radar of the last two hours
- **A bar on top** with the time, the weather and your phone: connected, online, and its battery if the
  phone shares it over Bluetooth (iPhones do, most Android phones don't)
- **Quick settings**: pull down from the top, or hold the button on top, for brightness, sleep timer,
  play and pause
- **Everything from the knob**: turn to move, press to choose. Hold it on the player to reach every
  button there. In Settings, press a row, turn to change it, press again to leave
- Large text and buttons, with nothing to tap behind the knob, and a keyboard that slides up below it
- Four preset buttons (hold to save what is playing), a clock screen, automatic brightness, and a
  frame rate readout and test

Without a Spotify link it still works as a Bluetooth screen: song, artist, position, lyrics, covers,
play, pause, skip and volume for whatever your phone is playing.

## First start

1. The screen asks you to turn on Bluetooth tethering and pair your phone.
2. It shows a QR code. Scan it, and your phone opens Spotify's own approval page. Tap Agree.
3. Or press **Just use Bluetooth**, and link Spotify later from Settings.

### Each person uses their own Spotify app ID

Spotify requires an app ID for its official sign-in, and gives a personal app five users at most, so
no shared ID can ship here. You need this once. Spotify asks that the app's owner has Premium.

1. Open [developer.spotify.com/dashboard](https://developer.spotify.com/dashboard) and create an app.
2. Tick **Web API** and add this redirect URI exactly: `https://amurikurthy.github.io/ThingRevived/`
3. Scan the code on the Car Thing. The first time, the page asks for the app's Client ID.

That page only passes the answer back to the Car Thing on your own tether. It works with anyone's ID,
stores nothing and holds none ([source](docs/index.html)). To skip the typing, put your ID into your
own copy of the ZIP on your computer:

```
python3 tools/personal_zip.py ThingRevived-0.1.1-terbium.zip
```

The result is named `ThingRevived-PERSONAL-…`. Do not share it. Sign-ins are kept on the Car Thing
only, and Spotify ends them after six months, when you scan again.

## Flashing

**Read this first.** The first flash replaces everything on the Car Thing. Going from one version of
ThingRevived to the next needs only step 3, and keeps your phone, Spotify link and settings.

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

The ZIP lands in `out/`.

## Testing

```
cd app && cargo test                             # protocol, parsing, timing and settings
cargo build --features shots && ../tests/app.sh  # the whole app against stand-in services
tests/terbium/check.sh out/ThingRevived-*.zip    # Terbium's own code opens and "flashes" the ZIP
tests/emulator.py FLASHED.img OUT_DIR            # starts the flashed image in QEMU
tests/phone/run.sh …                             # the same image, paired with a pretend phone
```

`tests/mock.py` stands in for Spotify, the lyrics, cover and weather services, with invented music.
`tests/app.sh` saves every screen to `out/shots`.

## How it is put together

| Folder | What is in it |
|---|---|
| `app/ui` | Every screen, in Slint |
| `app/src/app.rs` | State and behaviour. Runs on the drawing thread and never waits |
| `app/src/spotify` | Official sign-in (PKCE, no secret) and Web API |
| `app/src/bt` | Pairing, tethering, song details (AVRCP) and remote keys (HID) |
| `app/src/{art,lyrics,weather,radar}.rs` | Covers, LRCLIB lyrics, Open-Meteo, RainViewer |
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
  service, so lyrics are looked up only from the song details your phone sends over Bluetooth.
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
