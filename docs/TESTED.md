# What is tested, and what is not

ThingRevived 0.1.1, December 24, 2026. **Version 0.1.0 runs on a real Car Thing, with a real phone and
Spotify account. Version 0.1.1 has only run in the emulator so far.**

## Tested here

| What | How | Result |
|---|---|---|
| Bluetooth messages, lyric timing and matching, forecasts, settings, sign-in pages, list building | `cargo test` | 38 of 38 pass |
| Every screen and control by touch and by knob: pairing, QR link, home, player, lyrics, queue, devices, library, album, playlist, artist, search and keyboard, presets, settings, weather, radar, quick settings, Bluetooth-only mode | `tests/app.sh`: the real app against stand-ins for Spotify, LRCLIB, MusicBrainz, Open-Meteo, RainViewer and OpenStreetMap, with invented music | 83 of 83 checks pass, 40 pictures |
| Covers on a thin link that drops one picture in three | the same | The first shelf is complete after 8 s |
| Lyrics when the service is slow, broken, then back | the same | The last song's lines go at once, it asks again by itself, and says so only when that fails too |
| The ZIP | `tests/terbium/check.sh`: Terbium's own archive reader and flashing code, against a pretend device with the smallest storage in use | Opens, all 5 steps run |
| The system starts | `tests/emulator.py`: the disk image exactly as Terbium writes it, in QEMU | Makes its settings partition, draws the setup screen, tells the boot loader the start worked |
| Going from 0.1.0 to 0.1.1 | `OVER=used-disk.img tests/terbium/check.sh`: 0.1.1 flashed over a 0.1.0 that was paired and linked, then started | The phone reconnects by itself and the library loads, with no new pairing or link |
| Pairing, tethering, song details, remote keys, touch | `tests/phone/run.sh`: the same image paired with a second machine that acts as a phone, using BlueZ on both ends of an emulated radio | Pairs, gets online, links through the QR page, loads the library, reads song and position, play/pause and next reach the phone, and the cover follows the new song |
| No Spotify IDs in the repository, its history or the ZIP | `tools/check_ids.py`, also tried with planted IDs | None found; planted ones are caught |

## Not tested

- **Speed on a Car Thing, at 60 or at 120.** The emulator draws on the processor, so its numbers say
  nothing about the Mali chip. On a computer, with the graphics calls left out, one frame of a Library
  scroll takes the processor less than half of what it did in 0.1.0. Settings, Frame rate test
  measures the real thing.
- **The live weather, radar, map and lyrics services.** They were out of reach here, so the app was
  tried against stand-ins written from their documentation.
- **The phone's battery on a real phone.** It shows only if the phone offers it over Bluetooth.
- **The Broadcom radio start-up, light sensor and Flashing mode**, which the emulator has no parts for.
- **The factory reset and the SSH helper.**
- **An iPhone.**
