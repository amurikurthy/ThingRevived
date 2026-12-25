# Install ThingRevived 0.2

You need two files of the same version: the app for the phone (`ThingRevived-0.2.0.apk`) and the ZIP for
the Car Thing (`ThingRevived-0.2.0-terbium.zip`, not unpacked). Bluetooth tethering can stay off.

## The Car Thing

1. On a computer, open [terbium.app](https://terbium.app) in Chrome or Edge.
2. Unplug the Car Thing. Hold preset buttons 1 and 4 and plug it into the computer, in a port on the
   computer itself. The screen stays dark. From an earlier ThingRevived, **Settings, Flashing mode** does
   the same.
3. Connect it in Terbium, choose the ZIP as your own file, and start. Leave the cable alone until it says
   it is done.
4. Unplug it, then give it power without holding anything.

From an earlier version, your pairing and settings stay. For a first flash, read
[Flashing](../README.md#flashing) before you begin, because it replaces what is on the device.

## The phone

1. Get the APK onto the phone and open it. Allow the install when Android asks.
2. Open ThingRevived, press **Connect the Car Thing**, allow what it asks, and pick the Car Thing.
3. Press **Link Spotify** and tap Agree. The Client ID you used before is filled in by itself once the two
   are connected. If the box is empty, copy it from your app on Spotify's developer page.
4. Under **Permissions**, press **Fix** beside **Phone calls**, and then beside **Notification access**.
5. Android will call notification access a restricted setting. Close that, press **Open App info**, tap
   the three dots at the top, choose **Allow restricted settings**, go back, and press Fix again.
6. Press **Choose which apps pop up**. Only your text messages are on at first.

## Worth trying first

- Turn the Car Thing off and on: it should connect with nothing to press.
- Play something, then pause and skip from the Car Thing.
- Scroll the Library, then run **Settings, Frame rate test**.
- Have someone call you, and send you a text.

## If something is off

- **It doesn't connect.** In the app, press **Look for it now**, then **Set it up again**. If that doesn't
  help, choose **Phone, Forget and pair again** on the Car Thing, and remove ThingRevived from the
  phone's Bluetooth list too.
- **Play does nothing.** Open Spotify on the phone once. Android lets it sleep.
- **No pop-ups.** Check Notification access, and that the phone isn't on Do Not Disturb.
- **Going back.** Flash the ZIP of the earlier version the same way.
