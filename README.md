# ThingRevived

A fast music screen for the Spotify Car Thing (superbird), with a small Android app that brings it
what your phone plays, lyrics, weather, calls and the notifications you choose, and your Spotify library
if you link it. The two talk over Bluetooth and find each other by themselves.

**State: 0.3.6.** It runs on a real Car Thing with an Android phone, so far on one of each. See
[What is tested](#what-is-tested) before you flash.

**To install it**, get both files from [the releases](https://github.com/amurikurthy/ThingRevived/releases) and
follow [docs/INSTALL.md](docs/INSTALL.md).

| Home | Player | Lyrics |
|---|---|---|
| ![Home](docs/screens/home.png) | ![Player](docs/screens/player.png) | ![Lyrics](docs/screens/lyrics.png) |

| Weather | A call comes in | The phone app |
|---|---|---|
| ![Weather](docs/screens/weather.png) | ![A call](docs/screens/call.png) | <img src="docs/screens/phone-app.png" width="200" alt="The phone app"> |

## What it does

- **Home** with what you played lately, playlists, albums, top artists and the artists you follow
- **Library**, **search**, album, playlist and artist pages
- **From the song to more**: press the artist's name for their songs and albums, or the line above the title
  for the playlist or album that the song plays from. The button with the waves lists songs like it
- **Player** with cover, title, artist, seek, play, back, forward, shuffle, loop, like, queue and
  "play on" for your speakers and computers
- **Synced lyrics**, with one timing for all songs in Settings
- **Weather** on one screen: now, the next hours and five days
- **Any player on the phone**, with nothing linked: title, cover, lyrics, play, skip and seek, and
  shuffle, loop, like and what comes next where the player offers them, as Spotify does
- **Calls and notifications** as a small card on top, from the apps you pick. The screen under it stays
  in use, and Back puts it away
- **A page with every notification** that waits on the phone, from every app. Press one to read it whole, and
  turn the knob for the next
- **A bar on top** with the time, the weather, and whether your phone is there, online and charged
- **Quick settings**: pull down from the top, or hold the button on top, for brightness, the sleep timer
  and the clock screen
- **Everything from the knob**: turn to move, press to choose. Hold it on the player to reach every
  button there. In Settings, press a row, turn to change it, press again to leave
- **Four sizes** for everything on screen, Extra large to start with, each with nothing to tap behind the knob
- **A keyboard** laid out as on an Android phone, below the knob: rows set in by half a key, held letters
  for digits and signs, and keys that count when the finger lands beside them. Swipe over the letters to
  write a word at once, or tap in the text to put the cursor there. It goes away when you scroll
- **Updates from the phone**, over Bluetooth, with the version before kept to go back to
- Four preset buttons: hold one to save what is playing, or let it open a page or control playback
- A clock screen and automatic brightness

Without the app it still works as a Bluetooth screen: song, artist, position, play, pause, skip and
volume for whatever your phone is playing.

## Setting up

The short version of all this is in [docs/INSTALL.md](docs/INSTALL.md).

You need the two files of the same version: `ThingRevived-….apk` for the phone (Android 13 or later) and
the ZIP for the Car Thing, from [the releases](https://github.com/amurikurthy/ThingRevived/releases). Or
[build both](#building) yourself.

1. **Install the app.** Open the APK on the phone. Android asks to allow installs from the app you opened
   it with, and Play Protect may warn that it doesn't know the developer.
2. **Flash the Car Thing**, as [below](#flashing), and give it power.
3. In the app, press **Connect the Car Thing**, allow what Android asks, and pick ThingRevived. If both
   show a number, check that it is the same.
4. Under **Permissions** in the app, press **Fix** beside whatever isn't on. For notification access,
   Android first says it is a **restricted setting**, because the app isn't from a store. Close that
   message, open **App info**, tap the three dots at the top, choose **Allow restricted settings**, and
   press Fix again.
5. Under **On the Car Thing**, choose which apps may pop up. At first only your text messages do.
6. Only if you want your Spotify library on the Car Thing: press **Link Spotify**, as
   [below](#linking-spotify-if-you-want-its-library).

From then on nothing needs opening. When the Car Thing gets power it calls the phone, Android starts the
app, and the app gets Spotify ready, so the last song, its cover and its lyrics are there.

### What the app may do, and why

| Permission | For | Without it |
|---|---|---|
| Nearby devices | Talking to the Car Thing | Nothing works |
| Notification access (a switch in Settings) | The song on in any app, calls, pop-ups, and the notifications page | Spotify still works, but controls answer slower, and the rest is missing |
| Phone calls | Answering and hanging up. It can't place calls or see your call list | You see who calls, and answer on the phone |
| Notifications | The quiet note Android wants while an app stays connected | It still works |
| Companion device (you pick the Car Thing from Android's list) | Starting by itself | Open the app to connect |
| Installing apps (Android asks when you press Update) | Updating this app | Install the new APK by hand |
| Given at install: internet, running while connected, starting after a restart | Spotify, covers, lyrics, weather, looking for updates, and staying connected | |

What Android does not let an app do: turn on notification access or allow restricted settings by itself,
start again after someone pressed **Force stop**, or open Spotify on a locked phone's screen. Some phone
makers add battery saving that puts apps to sleep; if it stops connecting by itself, set ThingRevived to
**Unrestricted** under App info, Battery.

It never asks for location, contacts, messages, the call list or files. What your notifications say goes to
the Car Thing and nowhere else, and is never saved or logged. Android itself hides sign-in codes from apps
like this one.

The app is not an internet connection for the Car Thing. It answers a fixed list of questions, such as
"this album" or "the weather here" ([the list](docs/PLAN.md#the-link)), and makes those requests itself.

### Linking Spotify, if you want its library

The player needs no link: it uses what the Spotify app shows Android. Spotify keeps the rest, which is
your playlists and their songs, albums, search and "play on", behind its official sign-in. That needs an
app ID, and a personal app may have five users at most, so no shared ID can ship here. You make one once.
Spotify asks that the app's owner has Premium.

1. Open [developer.spotify.com/dashboard](https://developer.spotify.com/dashboard) and create an app.
2. Tick **Web API** and add this redirect URI exactly: `https://amurikurthy.github.io/ThingRevived/`
3. Copy its Client ID into the phone app. The client secret is not needed, so leave it where it is.

Then press **Link Spotify** and tap Agree on Spotify's own page. The return page only passes the answer
back to the app on the same phone. It works with anyone's ID, stores nothing and holds none
([source](docs/index.html)). Spotify ends sign-ins after six months, and the app then asks again.

## Flashing

**Read this first.** The first flash replaces everything on the Car Thing. From ThingRevived 0.1 or 0.2 it
needs only step 3, and keeps your phone and settings. From 0.3 on, new versions come through the phone app
and nothing is flashed.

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

### Later versions

1. The app looks every few hours whether [the releases](https://github.com/amurikurthy/ThingRevived/releases)
   have a newer one. It says so and gets it, and Android asks before it installs. The APK from that page,
   opened on the phone, does the same.
2. The app then says that it brings a newer Car Thing. Press **Update the Car Thing**, or **Install** in
   the Car Thing's Settings.

The update goes over Bluetooth while the music plays. It is signed, and a Car Thing takes only updates
signed with this project's key. It is put into a second copy of the system, and every file is checked
before the Car Thing restarts into it. If the new version doesn't get its screen and Bluetooth going, the
one before comes back by itself and says so.

For repairs, hold **ThingRevived** at the end of Settings for two seconds. That shows a login over USB
([docs/USB.md](docs/USB.md)), **Flashing mode**, which restarts into the USB mode with no buttons, and
numbers on how the screen is drawn.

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

### Releases

GitHub makes them from the sources, and nothing is uploaded by hand. When a pull request is merged into `main`,
[release.yml](.github/workflows/release.yml) builds Linux, the boot loader, Ubuntu's part and both apps, signs the update
and the APK, flashes the ZIP onto a pretend Car Thing and starts it, puts the update onto an older system, and leaves a
draft on the releases page. Publishing the draft is a person's last look. **Actions, release, Run workflow** does the
same without a pull request.

- **The number** is the one in `app/Cargo.toml` if that is later than every release and draft, and else one more than the
  last, so 0.3.6 is followed by 0.3.7. For another step, run `tools/version.py 0.4.0` in the pull request
- **What is new** comes from the part for that version in [docs/CHANGES.md](docs/CHANGES.md), or else from the titles of the pull
  requests
- **Who can**: everyone with the right to merge into this repository or to start its workflows. The two keys are secrets of
  the environment **release**, `UPDATE_KEY` and `APK_KEY`, which only `main` can use. A pull request gets its checks
  without them, and changes to the build are tried with throwaway keys ([system.yml](.github/workflows/system.yml))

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
| `phone/app` | The Android app around it: connection, permissions, player, calls and notifications |
| `os/kernel` | Linux 7.0.2 patches, device tree and options |
| `os/rootfs` | Files laid over a cut-down Ubuntu 24.04 |
| `os/scripts` | The build, one step per file |
| `tools` | Packing, updates, and the check that keeps IDs out of git |
| `docs` | The sign-in return page |

### Speed

There is no browser and no desktop underneath. The app draws straight to the panel through the
open-source driver for the Mali-G31 (Panfrost, OpenGL ES, page flips timed to the screen).

The panel shows 60 pictures a second. That is its one fixed mode, set by the clock its controller is given,
so more can be drawn but not shown. While something moves, the app always draws 120: two for each one the
panel shows, the second with newer knob and touch input, and the panel gets the newest that is finished.
That is for a quicker feel. There is no switch for it. A second drawing is left out only when the first
took so long that there is no time for it, for that one refresh.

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

`echo all > /run/thingrevived/tour` over the [USB login](docs/USB.md) goes through every screen by itself and
writes down how each was drawn. The aims are below.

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
  service, so lyrics are looked up only from the song details the phone's own player gives. That also works
  while the song plays on another device, if Spotify on the phone names it. If it is asleep, it is woken, and
  the lyrics page says so if that doesn't help. The phone may not say how far such a song is, so the time runs
  from the last place that it gave. A pause or a jump on the other device can go unnoticed until the next
  song, one on the Car Thing doesn't.
- **The phone app is for Android.** An iPhone can only pair as a remote: song, play, pause and skip.
- **Sound never plays through the Car Thing.** It has no speaker.
- **Playlists made by Spotify**, such as Discover Weekly or an artist's radio, don't show apps their
  songs, not even with a link. Play and Shuffle work, and the page then lists what is playing, what comes
  next and what it has heard from that playlist before. All others show their songs, also those that
  someone else made.
- **Spotify's song radio isn't open to apps**, and neither are its recommendations or an artist's top songs.
  Artist pages show songs from Spotify's search, then albums. "Songs like" mixes songs by the song's artists,
  by those they record with, and what stands beside them in your own playlists, then lists playlists about the
  artist.
- **No typing by voice.** Spotify's rules for developers do not allow controlling it by voice, and that
  covers a spoken search.
- **Play, skip and volume go out as a Bluetooth remote** when Spotify is not linked.

## Keeping IDs out

`tools/check_ids.py` stops a commit, a push, the build and CI if a Spotify ID or token is in any
tracked file. Turn the hooks on once per clone with `git config core.hooksPath .githooks`. `--zip FILE` looks
through a ZIP or an APK before it is published.

## Licence

GPL-3.0 for this project's own work, built on work by others; see [NOTICE.md](NOTICE.md). The flashable ZIP also
holds firmware that belongs to Amlogic, Spotify and Broadcom, and this licence doesn't cover it. It isn't in this
repository; the build fetches it.

Not made, approved or supported by
Spotify.
