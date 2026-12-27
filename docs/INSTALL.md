# Install ThingRevived 0.3

You need two files: the newest app for the phone (`ThingRevived-<version>.apk`, on the
[releases page](https://github.com/amurikurthy/ThingRevived/releases)) and a ZIP for the Car Thing
from 0.3.0 on (`ThingRevived-<version>-terbium.zip`, not unpacked). The app may be the newer of the two. This is the last time that the Car Thing has
to be flashed. After this, new versions go to it from the phone app, which finds them by itself. The ZIP isn't on that page,
because it holds two files that aren't ours to publish. The README says how to build it.

## The Car Thing

1. On a computer, open [terbium.app](https://terbium.app) in Chrome or Edge.
2. Unplug the Car Thing. Hold preset buttons 1 and 4 and plug it into the computer, in a port on the
   computer itself. The screen stays dark. From version 0.2, **Settings, Flashing mode** does the same.
3. Connect it in Terbium, choose the ZIP as your own file, and start. Leave the cable alone until it says
   it is done.
4. Unplug it, then give it power without holding anything.

From an earlier version, the pairing, your settings and the USB login stay. The first start takes a little
longer, because it makes room for updates. For a first flash, read [Flashing](../README.md#flashing) before
you begin, because it replaces what is on the device.

## The phone

1. Get the APK onto the phone and open it. It installs over the version before and keeps what was set.
2. New to it: open ThingRevived, press **Connect the Car Thing**, allow what it asks, and pick the Car Thing.
3. Under **Permissions**, press **Fix** beside whatever isn't on. **Notification access** brings the player,
   and **Start by itself** makes it connect with nothing to press.
4. Android may call notification access a restricted setting. Close that, press **Open App info**, tap the
   three dots at the top, choose **Allow restricted settings**, go back, and press Fix again.

Linking Spotify is only for its library: playlists, albums and search. The player works without.

## Worth trying first

- Close the app on the phone and restart the Car Thing. It should connect, and show the last song with its
  lyrics, with nothing to press.
- Swipe the shelves on Home sideways, and go back and forth between a song and Home.
- Type something in Search, with a finger and with the knob.
- **Settings, Size**: it starts with Extra large. Pick what reads best from where you sit.

## If something is off

- **It doesn't connect by itself.** Check **Start by itself** in the app. If the phone's maker puts apps to
  sleep, set ThingRevived to Unrestricted under App info, Battery. An app that was ended with **Force stop**
  has to be opened once.
- **It doesn't connect at all.** In the app, press **Look for it now**, then **Set it up again**. If that
  doesn't help, choose **Phone, Forget** on the Car Thing, and remove ThingRevived from the phone's
  Bluetooth list too.
- **No song shows, or no lyrics while another device plays.** Check Notification access. **Look at the report**
  at the end of the phone app says what the players on the phone did lately. It holds no song names, sign-ins
  or notification texts, and goes nowhere unless you share it.
- **No pop-ups.** Check that the phone isn't on Do Not Disturb.
- **Going back.** Flash the ZIP of the earlier version the same way. Its settings start over.
