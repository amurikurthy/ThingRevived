# Install ThingRevived

You need a Spotify Car Thing, an Android phone (13 or later), and a computer with Chrome or Edge for the first
time. After that, new versions come through the phone.

Get both files from the newest of [the releases](https://github.com/amurikurthy/ThingRevived/releases):

- `ThingRevived-<version>-terbium.zip` for the Car Thing. Leave it packed.
- `ThingRevived-<version>.apk` for the phone.

**Already on 0.3.0 or later?** Skip the first part. Open the new APK on the phone and press **Update the Car Thing**.

## 1. The Car Thing

The first flash replaces everything on it. [Flashing](../README.md#flashing) says how to make a backup first and
how to go back to Spotify's own software.

1. On the computer, open [terbium.app](https://terbium.app) in Chrome or Edge.
2. Unplug the Car Thing. Hold preset buttons 1 and 4 and plug it into the computer, in a port on the computer itself.
   The screen stays dark, and that is right.
3. Connect it in Terbium, choose the ZIP as your own file, and start. Leave the cable alone until it says it is done.
4. Unplug it, then give it power without holding anything. The first start takes a little longer.

From ThingRevived 0.1 or 0.2 it goes the same way, and the pairing and settings stay.

## 2. The phone

1. Get the APK onto the phone and open it. Android asks to allow installs from the app you opened it with, and Play
   Protect may warn that it doesn't know the developer.
2. Open ThingRevived, press **Connect the Car Thing**, allow what it asks, and pick the Car Thing. If both show a
   number, check that it is the same.
3. Under **Permissions**, press **Fix** beside whatever isn't on. **Notification access** brings the player, and
   **Start by itself** makes it connect with nothing to press.
4. Android may call notification access a restricted setting. Close that, press **Open App info**, tap the three dots
   at the top, choose **Allow restricted settings**, go back, and press Fix again.

Play something on the phone. The song, its cover and its lyrics show on the Car Thing.

## 3. Your Spotify library, if you want it

The player works without this. It adds your playlists, albums, search, artist pages and "play on". Spotify wants
everyone to use an app ID of their own for it, which takes a few minutes once and needs Premium:
[Linking Spotify](../README.md#linking-spotify-if-you-want-its-library).

## If something is off

- **The screen stays dark after flashing:** hold buttons 1 and 4, plug it in again, and flash once more.
- **It doesn't connect by itself:** set ThingRevived to **Unrestricted** under App info, Battery, on the phone.
- **Everything is too large or too small:** Settings, Size on the Car Thing. It starts with Extra large.
- **Anything else:** [open an issue](https://github.com/amurikurthy/ThingRevived/issues). In the phone app, **Look at
  the report** at the end shows what the app did, without sign-ins, song names or notification text. You choose
  whether to add it.
