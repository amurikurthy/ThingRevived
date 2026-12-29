# What is tested, and what is not

ThingRevived 0.3.6, December 27, 2026. On a real Car Thing so far: 0.2.1, a first test version of 0.3, 0.3.0
flashed, and 0.3.1, 0.3.4 and 0.3.6 as updates from the phone app.

With 0.3.6 its owner reports that everything works as it should, on an Android phone and with the real Spotify, also
lyrics while the car plays the music. That is one Car Thing and one phone, and how smoothly it draws hasn't been
measured since 0.3.1. The 0.3.6 ZIP has been flashed in the emulator only; the 0.3.0 ZIP, built the same way, on the
real one.

The files on the releases page are built by GitHub from the same source, and are not the very files that ran there. Linux and
Ubuntu's part come out byte for byte the same. The app is compiled anew. Each release says what it went through first.

## On a real Car Thing, version 0.2.1

Measured over USB, 20 seconds a screen, by the app's own counter. The panel changes its picture 60 times a
second, and the app aims to draw twice for each.

| Screen | Drawn a second | Shown a second | Late a second | Longest wait | Processor, for one drawing (95%) | Graphics chip |
|---|---|---|---|---|---|---|
| Home, sideways | 48.0 | 45.0 | 8.1 | 100 ms | 7.1 ms | 2.6 ms |
| Library | 56.7 | 55.5 | 3.2 | 117 ms | 9.4 ms | 2.5 ms |
| Player, opening and closing | 52.6 | 51.7 | 7.4 | 117 ms | 8.0 ms | 7.8 ms |
| Keyboard | 37.1 | 18.1 | 9.2 | 117 ms | 8.2 ms | 3.7 ms |

So nothing held even 60. The graphics chip has room, and the processor doesn't: at 120 a drawing may take
8.3 ms in all.

## On a real Car Thing, the first test version of 0.3

The same Car Thing and the same day, with the app going through 32 movements by itself, twice
(`/run/thingrevived/tour`). A picture is late when the panel should have had a new one and got none.

| | First time | Second time |
|---|---|---|
| Movements with 60 shown a second and none late | 20 of 32 | 23 of 32 |
| Late pictures in all | 36 | 35 |

Home, up and down, had 60 shown and none late both times, at 3 ms for the processor and 2 ms for the graphics
chip. What fell short, and what has been done about it since, still to be measured on the Car Thing:

| Movement | Shown a second, the two times | The reason | Since |
|---|---|---|---|
| The queue, down | 51, 40 | A background that the graphics chip mixed again for every drawing, and new covers | Drawn once and moved |
| Further down the Library | 50, 48 | Each new row was made on the picture it came in on, about 8 ms each | Made ahead, and one at a time |
| Lyrics | 30, 55 | The lines' color was animated, which sets the letters again | Drawn once, then only more or less see-through |
| Opening the lyrics | 45, 34 | A whole song's lines were set as they slid in | Set when they arrive |
| Opening the queue | 35, 60 | The page behind was mixed again for every drawing | Covered instead |

## On a real Car Thing, version 0.3.1

The same movements and more, at Extra large, twice.

| | First time | Second time |
|---|---|---|
| Movements with 60 shown a second and none late | 37 of 39 | 39 of 44 |
| Late pictures in all | 2 | 10 |
| Longest wait | 33 ms | 33 ms |
| Drawn a second | 56 to 115 | 60 to 112 |

The late ones came when a finger flung the Library, a playlist's songs or a shelf on Home. A drawing with a new
row in it takes 8 to 11 ms there, and one without 3 to 4. What takes the time is setting its letters, and that is still
so in 0.3.2. Many movements were drawn 60 times a second and not 120: an animation that had nothing new to show
for the second drawing went without it. From 0.3.2 it gets one, not yet measured there. The queue and some of
the shelf's steps had nothing to scroll. From 0.3.2 the run brings its own.

The panel has one mode, 60 pictures a second. That is all it can physically show. The app draws up to twice for
each and the panel gets the newest.

## What each drawing costs now

`BENCH=1 tests/app.sh` runs every movement through the real drawing code, on a computer, with a graphics
chip that only counts what it is told. A computer is about 15 times faster than the Car Thing at this, so the
times only mean something beside each other. "Before" is 0.3 before cards, rows and keys were kept as pictures.

| Movement | Before: 95% of drawings under | Now | Before: orders to the chip | Now |
|---|---|---|---|---|
| Home, down | 1.23 ms | 0.53 ms | 591 | 116 |
| A shelf, sideways | 1.19 ms | 0.54 ms | 438 | 110 |
| Library, down | 1.27 ms | 0.43 ms | 444 | 36 |
| A playlist's songs | 1.56 ms | 0.49 ms | 505 | 28 |
| The queue, down | 1.96 ms | 0.49 ms | 649 | 70 |
| Settings, down | 0.95 ms | 0.20 ms | 453 | 54 |
| To Search, with the keyboard | 0.98 ms | 0.52 ms | 307 | 61 |
| Typing | 2.33 ms | 0.63 ms | 414 | 101 |

The first picture of a page that has not been open since the start takes 1 to 3 ms there.

**This is not yet a claim that every movement is smooth on the Car Thing.** That takes the same measurement there
with each version, which `docs/USB.md` describes.

## Tested here

| What | How | Result |
|---|---|---|
| The link's format, updates and their signatures, Bluetooth messages, a phone that is slow to answer, lyric timing, forecasts, settings, touch, keyboard, words from a swipe, pacing | `cargo test` | 48 of 48 pass |
| Every screen at all four sizes, by touch and by knob, with all data through the phone app's own code, over a link held to 150 KB a second | `tests/app.sh`: against stand-ins for Spotify, LRCLIB, MusicBrainz and Open-Meteo, with invented music | All checks pass, 78 pictures |
| Thumbs on Home: arcs, slants, slow starts, short flicks, a turn on the way, a touch that stops a shelf or comes right after a swipe | the same | Each moves what it is meant for, and none opens an album |
| Nothing overlaps, is cut off or sits under the knob: some 80 screens at each of the four sizes, with very long and odd names | `GALLERY=0123 tests/app.sh`, which walks through everything on screen and measures it, and then a look at the pictures | Passes |
| What the knob is on ends up all in view: Home, Library, liked songs, a playlist, an album, Search, Settings, notifications, the queue, at each size, with slow and fast turns, after a finger, while a list glides, and when a shelf is filled anew | the same | Passes |
| Swipe typing | 51 words, each swiped ten times by a made-up sloppy finger | 84% right at once, 99% among the four words offered |
| Without linking Spotify: song, cover, lyrics, queue, shuffle, repeat and like through the phone's own player | the same | Pass |
| The Android app: screens, sign-in, notifications, calls, players, waking Spotify, updates, and when the app may update itself | `phone/test.sh`: the app's own classes on Android 16's code, with Robolectric standing in for the hardware | 18 of 18 pass |
| The phone app updates itself: from 0.3.6 with its old button, then without a tap, not while it is open, with a version that has another signature, and when Android wants a tap | `tests/phone-update.sh`, by GitHub, on Android 13 and 16 in an emulator, with made-up versions | Pass. The one with another signature is refused and not tried again |
| The 0.3 app on the 0.2.1 system, started the way `docs/USB.md` says | in the emulator, over its network cable | Starts, draws, and goes through every screen |
| Flashing the ZIP with Terbium's own code | `tests/terbium/check.sh`, onto a pretend device, empty and with 0.2.1 in use, which then starts in the emulator | Every step runs, it starts, and what was set up in 0.2.1 is kept |
| Setting it up: pairing, the phone app, home, library | two emulated machines joined by an emulated radio, `tests/phone/run.sh` | Pass, and both find each other again after a restart |
| An update from the phone app, 0.3.0 to a made-up 0.3.1 | the same, over the emulated Bluetooth, from the row in Settings | 8.3 MB come over, it installs, starts, and the phone is connected again with everything as it was |
| The real 0.3.1 onto 0.3.0, where the clock and the song's title came in seconds late after a start on a slow machine | the same | It installs, and they are there within seconds of the first picture |
| 0.3.2 onto 0.3.1, pressed in Settings | the same | 8.4 MB come over, it starts at Extra large with the pairing, the phone and Spotify kept |
| 0.3.3 onto 0.3.2, pressed in Settings | the same | Installed and started, Extra large, pairing and Spotify kept |
| 0.3.6 onto 0.3.5, pressed in Settings | the same | Installed and started, pairing and Spotify kept |
| A release that GitHub built: the ZIP, and the update from any version since 0.3.0 | `tests/release.sh`, by GitHub, before a draft appears. Terbium's own code flashes the ZIP onto a pretend device, which then starts. The Car Thing's own code puts the update onto a system with only what all versions have in common | Has to end in the same system, byte for byte, or there is no draft |
| The 0.3.6 ZIP, flashed fresh and over a 0.3.5 in use | `tests/terbium/check.sh`, then the same machines | Fresh it starts and pairs. Over 0.3.5 the pairing, the phone and Spotify are kept |
| The notifications page: every one from every app and none that only says something is running, opening one, going on with the knob, others coming and going meanwhile, no access | `tests/app.sh` and `phone/test.sh` | Pass, with invented ones |
| The song's cover when the size changes, also while the cover is still loading, at each size | `tests/app.sh`, `GALLERY=3` | Pass. Before 0.3.3 it was lost until the next song |
| Lyrics while the song plays on another device: moved there halfway, started there, the next song, a pause on the Car Thing, Spotify asleep on the phone | `tests/app.sh` and `phone/test.sh`, with a player that behaves as Spotify is reported to | Pass, and it works with the real Spotify |
| Pause, play, a jump and the next song in Spotify on the phone, while Spotify's service learns of it up to 2.5 seconds later; the end of a playlist; a song that moves to a speaker, and a pause there | `tests/app.sh` and `phone/test.sh`, with stand-ins for Spotify's player and its service | Pass from 0.3.7 on. In 0.3.6 a pause took until the next question to Spotify, up to 15 seconds. Not yet tried on a real Car Thing |
| From the player to its artist, to one of several, to the playlist or list it plays from, and to songs like it; a song there plays when pressed; Back leads to the player again | `tests/app.sh`, against a stand-in for Spotify | Pass. How good the real "Songs like" lists are only Spotify can show |
| An update whose app does not start | the same | It is tried twice, and then the version before starts again, with the phone connected |
| Power lost while an update installs, at four moments, and at two right after | the emulated machine is stopped dead and started again | During it: the old version starts, and a second try works. After it: the new one starts |
| No Spotify IDs in the repository, its history or the ZIP | `tools/check_ids.py` | None found |

## Only a real phone and a real Car Thing can show

- **Smoothness.** The emulator draws on the processor, so its numbers say nothing about the Car Thing.
- **Other phones**: one has been used so far. Phone makers differ, most of all in how their battery saving treats an
  app that has to wake up when the Car Thing calls.
- **How a phone's maker and Google Play Protect treat an app that updates itself.** The emulators showed neither, nor
  Google's rule for unregistered developers.
- **The speed of the link**, and so how long an update takes.
- **The live Spotify, lyrics and weather services**, which the tests here replace with stand-ins.
- **The Broadcom radio start-up, light sensor and Flashing mode**, which the emulator has no parts for.
