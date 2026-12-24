# What is tested, and what is not

ThingRevived 0.1.0, December 24, 2026. **None of this ran on a real Car Thing or with a real phone,
Spotify account or lyrics service.**

## Tested here

| What | How | Result |
|---|---|---|
| Bluetooth messages, lyric timing, settings, sign-in pages, list building | `cargo test` | 30 of 30 pass |
| Every screen and control: pairing, QR link, home, player, lyrics timing, queue, devices, library, album, playlist, artist, search, presets, settings, weather, Bluetooth-only mode | `tests/app.sh`: the real app against stand-ins for Spotify, LRCLIB, MusicBrainz and Open-Meteo, with invented music | 48 of 48 checks pass, 26 pictures |
| The ZIP | `tests/terbium/check.sh`: Terbium's own archive reader and flashing code, against a pretend device with the smallest storage in use | Opens, all 5 steps run |
| The system starts | `tests/emulator.py`: the disk image exactly as Terbium writes it, in QEMU | Makes its settings partition, draws the setup screen, tells the boot loader the start worked |
| Pairing, tethering, song details, remote keys, touch | `tests/phone/run.sh`: the same image paired with a second machine that acts as a phone, using BlueZ on both ends of an emulated radio | Pairs, gets online, links through the QR page, loads the library, reads song and position, play/pause and next reach the phone, and the cover follows the new song |
| No Spotify IDs in the repository, its history or the ZIP | `tools/check_ids.py`, also tried with planted IDs | None found; planted ones are caught |

## Not tested

- **The boot loader, panel, touch panel, knob, buttons, light sensor and Mali graphics chip.** The
  drivers come from yocto-superbird, which runs on real Car Things, but this build of them has not.
- **Speed.** The emulator draws on the processor. Frame rate, response, start time and memory use
  need a real Car Thing. Settings, Frame rate test measures them.
- **A real Android phone or iPhone.** Android ignores ordinary Bluetooth music keys from anything
  that is not playing its sound, so ThingRevived sends them as a Bluetooth remote instead. That
  should work and has not been tried on Android or iOS.
- **Spotify's real sign-in and API.** Written to its December 2026 documentation, tried only
  against a stand-in.
- **The Broadcom radio start-up**, which the emulator has no chip for.
- **Reconnecting by itself after a restart, the factory reset, Flashing mode and the SSH helper.**
- **Lyrics on the flashed image.** They were checked in the app on a computer, not over the emulated
  radio.
