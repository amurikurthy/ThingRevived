# What is tested, and what is not

ThingRevived 0.3.0, December 26, 2026. **It is being tested and is not released.** The latest version that ran
on a real Car Thing is 0.2.1, and its numbers are below, as what 0.3 has to beat.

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

## 0.3: what each drawing costs now

`BENCH=1 tests/app.sh` runs every movement through the real drawing code, on a computer, with a graphics
chip that only counts what it is told. A computer is several times faster than the Car Thing, so the times
only mean something beside each other. "Before" is 0.3 before cards, rows and keys were kept as pictures.

| Movement | Before: 95% of drawings under | Now | Before: orders to the chip | Now |
|---|---|---|---|---|
| Home, down | 1.23 ms | 0.40 ms | 591 | 99 |
| A shelf, sideways | 1.19 ms | 0.82 ms | 438 | 61 |
| Library, down | 1.27 ms | 0.16 ms | 444 | 17 |
| A playlist's songs | 1.56 ms | 0.34 ms | 505 | 16 |
| The queue, down | 1.96 ms | 0.86 ms | 649 | 111 |
| Settings, down | 0.95 ms | 0.20 ms | 453 | 44 |
| To Search, with the keyboard | 0.98 ms | 0.37 ms | 307 | 59 |
| Typing | 2.33 ms | 1.12 ms | 414 | 201 |

**This is not yet a claim that 0.3 is smooth on the Car Thing.** That takes the same measurement there, which
`docs/USB.md` describes.

## Tested here

| What | How | Result |
|---|---|---|
| The link's format, updates and their signatures, Bluetooth messages, a phone that is slow to answer, lyric timing, forecasts, settings, touch, keyboard, pacing | `cargo test` | 38 of 38 pass |
| Every screen at all four sizes, by touch and by knob, with all data through the phone app's own code, over a link held to 150 KB a second | `tests/app.sh`: against stand-ins for Spotify, LRCLIB, MusicBrainz and Open-Meteo, with invented music | All checks pass, 69 pictures |
| Without linking Spotify: song, cover, lyrics, queue, shuffle, repeat and like through the phone's own player | the same | Pass |
| The Android app: screens, sign-in, notifications, calls, players, waking Spotify, updates | `phone/test.sh`: the app's own classes on Android 16's code, with Robolectric standing in for the hardware | 12 of 12 pass |
| The 0.3 app on the 0.2.1 system, started the way `docs/USB.md` says | in the emulator, over its network cable | Starts, draws, and goes through every screen |
| No Spotify IDs in the repository, its history or the ZIP | `tools/check_ids.py` | None found |

## Only a real phone and a real Car Thing can show

- **Smoothness.** The emulator draws on the processor, so its numbers say nothing about the Car Thing.
- **The app on a real phone**: Android's own Bluetooth, waking up when the Car Thing calls, starting Spotify,
  and how a phone maker's battery saving treats it.
- **The speed of the link**, and so how long an update takes.
- **The live Spotify, lyrics and weather services**, which were out of reach here.
- **The Broadcom radio start-up, light sensor and Flashing mode**, which the emulator has no parts for.
