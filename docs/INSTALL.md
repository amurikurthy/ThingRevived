# Help with installing

**The steps are in [the README](../README.md#install)**, from a Car Thing as Spotify sold it to a working one. This page is
for when one of them goes differently, and for two things to read up on: [permissions](#permissions) and
[a backup](#a-copy-of-what-is-on-it-now).

## USB mode and Terbium

| What you see | What to do |
|---|---|
| Spotify's logo, or ThingRevived, instead of a black screen | It started normally. Unplug it, press presets 1 and 4 down first, and keep both down while you plug it in |
| Terbium says **This browser can't flash** | Use Chrome or Edge on a computer. Firefox and Safari can't, and neither can a browser on an iPhone |
| No **GX-CHIP** in the list | Try another cable, because some only carry power, and a port on the computer itself. Then press **Don't see your device?** in Terbium. On Windows and Linux it gives you a one-time setup to run |
| **Couldn't connect** | Unplug it, hold the buttons again, and press **Try again**. If it keeps failing, try another cable, port or computer |
| **The device came unplugged**, or the cable was pulled while it was flashing | Press **Start over** in Terbium, and go through the steps again from the buttons. The Car Thing may not start until that has gone through |
| The screen stays black after a finished flash | Unplug it, wait a few seconds, and plug it into power without touching any button. If nothing comes, flash it again, or go back with **Factory Reset to Spotify** |

**What could leave it unable to start:** two of the steps in the ZIP write the boot loader. If the cable is pulled at that
moment, the screen may stay dark. Buttons 1 and 4 should still bring up USB mode, because that mode is built into the chip,
and then you can flash again. The projects that this one builds on describe it that way.

## The phone app

| What you see | What to do |
|---|---|
| Android doesn't install the app because of its **unverified developer** | Allow such apps once, which takes 24 hours the first time: [step 4](../README.md#4-install-the-app-on-your-phone) |
| **App not installed**, with an older ThingRevived on the phone | Someone else built that one. Remove it, and install the new one |
| ThingRevived isn't in the list of devices | The Car Thing has to be on and near, and show **Connect your phone**. Turn the phone's Bluetooth off and on |
| **Restricted setting** at notification access | **Open App info** in the ThingRevived app, the three dots at the top, **Allow restricted settings**, back, and **Fix** again. The entry only appears after Android has refused once |
| It connected before and doesn't any more | Open the app. It says what is missing. **Set it up again** pairs the two anew |
| It stops connecting by itself after a while | Some phone makers put apps to sleep to save battery. Set ThingRevived to **Unrestricted** under App info, Battery. After **Force stop**, open the app once |
| **The app and the Car Thing come from different versions** | Press **Update the Car Thing** in the app |
| The app doesn't update itself | It waits until the Car Thing is off, or has long been quiet. **Look at the report** says how the last try went. If Android turned it down because of its **unverified developer**, allow such apps and leave that on: [step 4](../README.md#4-install-the-app-on-your-phone) |
| Everything is too large or too small | **Settings, Size** on the Car Thing. It starts with Extra large |
| No lyrics | The lyrics page says why. Not every song has them |
| Playlists, search or "play on" are missing | They need [Spotify linked](../README.md#your-spotify-library) |

Still stuck? [Open an issue](https://github.com/amurikurthy/ThingRevived/issues), with the text from **Look at the report** at the
end of the phone app. It has no song names, sign-ins or messages in it, and you see it before it goes anywhere.

## Permissions

| Permission | For | Without it |
|---|---|---|
| Nearby devices | Talking to the Car Thing | Nothing works |
| Notification access | The song that is on in any app, calls, pop-ups, and the notifications page | Spotify still works, but controls answer slower, and the rest is missing |
| Phone calls | Answering and hanging up. It can't place calls or see your call list | You see who calls, and answer on the phone |
| Notifications | The quiet note that Android wants while an app stays connected | It still works |
| Start by itself (you pick the Car Thing from Android's list) | Connecting with nothing to open | Open the app to connect |
| Installing apps (Android may ask the first time you press **Update this app**) | Updating the app. It installs nothing but itself | Install the new APK by hand |
| Given at install: internet, running while connected, starting after a restart | Spotify, covers, lyrics, weather, looking for updates, updating itself without a tap each time, and staying connected | |

It never asks for location, contacts, messages, the call list or files. What your notifications say goes to the Car Thing and
nowhere else, and is never saved or logged. Android itself hides sign-in codes from apps like this one.

Two things Android doesn't let an app do for you: turn on notification access, and open Spotify on a locked phone.

## A copy of what is on it now

Terbium writes to the Car Thing but doesn't make backups. [superbird-tool](https://github.com/thinglabsoss/superbird-tool) does. It
runs on a computer with Python, from its own folder, and its page covers the USB driver that Windows needs. Do this before the
first flash:

1. Unplug the Car Thing, hold presets 1 and 4, and plug it into the computer.
2. Run `python3 superbird_tool.py --burn_mode`, then `python3 superbird_tool.py --dump_device backup`.
3. Keep the folder `backup` somewhere safe. It holds your own device's data and can't be made again later.

To put it back, get the Car Thing into USB mode again and run `python3 superbird_tool.py --restore_device backup`.

Without a copy, **Factory Reset to Spotify** in Terbium brings back Spotify's original software, boot loader and partitions.
