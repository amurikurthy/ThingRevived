# What is tested, and what is not

ThingRevived 0.3.0 and 0.3.1, December 26, 2026. **It is being tested and is not released.** What ran on
a real Car Thing so far is 0.2.1, and a first test version of 0.3.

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

**This is not yet a claim that 0.3 is smooth on the Car Thing.** That takes the same measurement there with the
next version, which `docs/USB.md` describes.

## Tested here

| What | How | Result |
|---|---|---|
| The link's format, updates and their signatures, Bluetooth messages, a phone that is slow to answer, lyric timing, forecasts, settings, touch, keyboard, words from a swipe, loudness of the microphones, pacing | `cargo test` | 48 of 48 pass |
| Every screen at all four sizes, by touch and by knob, with all data through the phone app's own code, over a link held to 150 KB a second | `tests/app.sh`: against stand-ins for Spotify, LRCLIB, MusicBrainz and Open-Meteo, with invented music | All checks pass, 73 pictures |
| Thumbs on Home: arcs, slants, slow starts, short flicks, a turn on the way, a touch that stops a shelf or comes right after a swipe | the same | Each moves what it is meant for, and none opens an album |
| Typing by voice, from the key to the search | the same, with a tone for the microphones and a stand-in for the phone's speech service | Pass |
| Swipe typing | 51 words, each swiped ten times by a made-up sloppy finger | 84% right at once, 99% among the four words offered |
| Without linking Spotify: song, cover, lyrics, queue, shuffle, repeat and like through the phone's own player | the same | Pass |
| The Android app: screens, sign-in, notifications, calls, players, waking Spotify, updates | `phone/test.sh`: the app's own classes on Android 16's code, with Robolectric standing in for the hardware | 15 of 15 pass |
| The 0.3 app on the 0.2.1 system, started the way `docs/USB.md` says | in the emulator, over its network cable | Starts, draws, and goes through every screen |
| Flashing the ZIP with Terbium's own code | `tests/terbium/check.sh`, onto a pretend device, empty and with 0.2.1 in use, which then starts in the emulator | Every step runs, it starts, and what was set up in 0.2.1 is kept |
| Setting it up: pairing, the phone app, home, library | two emulated machines joined by an emulated radio, `tests/phone/run.sh` | Pass, and both find each other again after a restart |
| An update from the phone app, 0.3.0 to a made-up 0.3.1 | the same, over the emulated Bluetooth, from the row in Settings | 8.3 MB come over, it installs, starts, and the phone is connected again with everything as it was |
| The real 0.3.1 onto 0.3.0, where the clock and the song's title came in seconds late after a start on a slow machine | the same | It installs, and they are there within seconds of the first picture |
| An update whose app does not start | the same | It is tried twice, and then the version before starts again, with the phone connected |
| Power lost while an update installs, at four moments, and at two right after | the emulated machine is stopped dead and started again | During it: the old version starts, and a second try works. After it: the new one starts |
| The recording code for the microphones | in the emulator, on Linux's own sound loop | Opens, and reads at the right pace |
| No Spotify IDs in the repository, its history or the ZIP | `tools/check_ids.py` | None found |

## Only a real phone and a real Car Thing can show

- **Smoothness.** The emulator draws on the processor, so its numbers say nothing about the Car Thing.
- **The microphones**, and how well the phone's own speech service understands them. The emulator has neither.
- **The app on a real phone**: Android's own Bluetooth, waking up when the Car Thing calls, starting Spotify,
  and how a phone maker's battery saving treats it.
- **The speed of the link**, and so how long an update takes.
- **The live Spotify, lyrics and weather services**, which were out of reach here.
- **The Broadcom radio start-up, light sensor and Flashing mode**, which the emulator has no parts for.
