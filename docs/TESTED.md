# What is tested, and what is not

ThingRevived 0.2.0, December 24, 2026. **The phone app and this version of the Car Thing's system have
only run in emulators.** Version 0.1.0 ran on a real Car Thing, with a real phone and Spotify account.

## Tested here

| What | How | Result |
|---|---|---|
| The link's format, Bluetooth messages, lyric timing and matching, forecasts, settings, list building | `cargo test` | 40 of 40 pass |
| Every screen of the Car Thing by touch and by knob, with no tether and all data through the phone app's own code, over a link held to 150 KB a second | `tests/app.sh phone`: against stand-ins for Spotify, LRCLIB, MusicBrainz, Open-Meteo, RainViewer and OpenStreetMap, with invented music | 104 of 104 checks pass, 46 pictures. The first shelf is complete after 3 s, lyrics after 0.1 s |
| Pop-ups, calls (answer, decline, hang up), another app's player, a phone that goes offline and comes back, page buttons, colors | the same | All pass. A press meant for the music doesn't answer a call |
| The old way, over a tether and without the app | `tests/app.sh` | 85 of 85 checks pass, 42 pictures |
| The Android app: its screens, Fix buttons, sign-in and its refusal of a sign-in it didn't start, the choice of apps, which notifications go out and which don't, hidden text, calls, players, pictures, and the service that connects | `phone/test.sh`: the app's own classes on Android 16's code, with Robolectric standing in for the hardware | 9 of 9 pass |
| The app file | `apksigner verify`, and compiled a second time against Android 13 to find anything that version lacks | Valid. What is newer than Android 13 is only used where it exists |
| The ZIP | `tests/terbium/check.sh`: Terbium's own archive reader and flashing code, against a pretend device with the smallest storage in use | Opens, all 5 steps run |
| Both sides over Bluetooth, tethering off | `APP=1 tests/phone/run.sh`: the image exactly as flashed, and a second machine as the phone, both with BlueZ, joined by an emulated radio. The phone finds the app's channel by its number, as Android does | Pairs, connects, links, loads home, library and covers, and sets the clock, with no network on the Car Thing |
| A restart of both | the same, on the same disks | Connects by itself, with nothing to press, and Pause reaches Spotify |
| Flashing 0.2 over a used 0.1.0 | `OVER=used-disk.img tests/terbium/check.sh`, then started with the phone it was paired with | Keeps the pairing and settings, and the app connects by itself. Spotify is linked once more, on the phone |
| The sign-in return page | its script run with good, refused and forged answers | Goes to the app for its own sign-ins, to a tethered Car Thing for its, and nowhere for the rest |
| No Spotify IDs in the repository, its history or the ZIP | `tools/check_ids.py` | None found |

## Only a real phone and a real Car Thing can show

- **The app on a real phone.** Android's own Bluetooth, its pairing window, starting by itself after a
  restart, and how a phone maker's battery saving treats the app.
- **Real calls and notifications**, and answering with the phone's own call app.
- **Starting a sleeping Spotify app** from the Car Thing.
- **The speed of the link.** Bluetooth between these two should carry 100 to 200 KB a second; it hasn't
  been measured.
- **Speed on the Car Thing, at 60 or at 120.** The emulator draws on the processor, so its numbers say
  nothing about the Mali chip. Settings, Frame rate test measures the real thing.
- **The live Spotify, lyrics, weather, radar and map services**, which were out of reach here.
- **The Broadcom radio start-up, light sensor and Flashing mode**, which the emulator has no parts for.
- **The factory reset and the SSH helper**, and **an iPhone** over a tether.
