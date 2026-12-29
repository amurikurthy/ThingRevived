<h1 align="center">ThingRevived</h1>

<p align="center">
  A fast, full music screen for the Spotify Car Thing.<br>
  It gets everything it shows from your Android phone, over Bluetooth.
</p>

<p align="center">
  <a href="https://github.com/amurikurthy/ThingRevived/releases/latest"><b>Download</b></a> ·
  <a href="#install"><b>Install</b></a> ·
  <a href="docs/INSTALL.md"><b>Help</b></a> ·
  <a href="docs/CHANGES.md"><b>What changed</b></a> ·
  <a href="docs/BUILDING.md"><b>Build it</b></a>
</p>

<p align="center">
  <img src="docs/screens/player.png" width="800" alt="The player: a large cover, the song and its artist, play, skip, shuffle and repeat, and buttons for like, lyrics, queue and similar songs">
</p>

ThingRevived replaces the software on the Car Thing with its own system: Linux underneath, and one app that draws
every screen straight to the panel. A small Android app brings it what your phone plays, lyrics, weather, calls and
notifications. The two find each other whenever the Car Thing gets power, with nothing to open.

## What it does

<table>
  <tr>
    <td width="50%" valign="top"><img src="docs/screens/home.png" alt="Home, with shelves of what was played lately and playlists"><br><b>Home.</b> What you played lately, playlists, albums, and the artists you follow</td>
    <td width="50%" valign="top"><img src="docs/screens/lyrics.png" alt="Lyrics, with the line that is sung highlighted"><br><b>Lyrics</b> in time with the song, also while it plays on another device</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><img src="docs/screens/artist.png" alt="An artist's page with songs and albums"><br><b>From the song to more.</b> Press the artist's name for their page, or the line above the title for the playlist or album it plays from</td>
    <td width="50%" valign="top"><img src="docs/screens/songs-like.png" alt="Songs like the one that is playing"><br><b>Songs like this one</b>, mixed from its artists, who they record with, and your own playlists</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><img src="docs/screens/notifications.png" alt="The notifications page"><br><b>Notifications.</b> Every unread one on a page of its own, and pop-ups from the apps you choose</td>
    <td width="50%" valign="top"><img src="docs/screens/call.png" alt="A call comes in over the player"><br><b>Calls.</b> See who it is, answer, decline and hang up</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><img src="docs/screens/search.png" alt="Search with the keyboard open"><br><b>Search</b>, with a keyboard laid out as on your phone. Tap, or swipe over the letters</td>
    <td width="50%" valign="top"><img src="docs/screens/weather.png" alt="Weather: now, the next hours and five days"><br><b>Weather</b> on one screen: now, the next hours, and five days</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><img src="docs/screens/quick-settings.png" alt="Quick settings: brightness, sleep timer, clock screen"><br><b>Quick settings.</b> Pull down from the top for brightness, the sleep timer and Settings</td>
    <td width="50%" valign="top"><img src="docs/screens/clock.png" alt="The clock screen"><br><b>A clock screen</b> for when nothing has to be pressed</td>
  </tr>
</table>

And:

- **Any player.** Song, cover, lyrics and controls work with whatever plays on the phone. Spotify gives the most
- **Queue, shuffle, repeat, like**, and choosing which of your devices plays
- **The knob does everything.** Turn to move, press to choose. On the player it is the volume, and holding it reaches
  every button there
- **Four preset buttons.** Hold one to save what is playing, or let it open a page or control playback
- **Four sizes** for everything on screen, from Small to Extra large
- **Updates over Bluetooth**, with the version before kept to go back to

<table>
  <tr>
    <td width="50%" valign="top"><img src="docs/screens/size-small.png" alt="The library at the size Small"><br><b>Small</b></td>
    <td width="50%" valign="top"><img src="docs/screens/size-extra-large.png" alt="The library at the size Extra large"><br><b>Extra large</b>, which it starts with</td>
  </tr>
</table>

*Every picture here comes from the app itself. The music, the people and the messages in them are invented.*

## Before you start

You need:

- a **Spotify Car Thing** and a **USB-A to USB-C cable** that carries data, such as the one it came with
- a **computer** with **Chrome** or **Edge**, only for the first install
- an **Android phone** with Android 13 or later. An iPhone can pair as a simple remote, but gets no app

Good to know:

- **The first install erases the Car Thing**, Spotify's own software included. There is a
  [way back](#going-back-to-spotifys-software).
- **How far it is tested.** 0.3.6 runs on one real Car Thing with one Android phone, where it arrived as an update. The
  0.3.6 ZIP itself has only been flashed onto an emulated Car Thing so far. An earlier ZIP, 0.3.0, was flashed onto the
  real one. [All that was tried](docs/TESTED.md)
- **Android may ask for a day's wait** before it installs apps from outside a store. [See step 4](#4-install-the-app-on-your-phone)
  before you plan an evening around this.

## Install

From a Car Thing as Spotify sold it to a working one, in six steps. If something goes differently,
[docs/INSTALL.md](docs/INSTALL.md) has the answers.

**Already on ThingRevived 0.3.0 or later?** You don't flash anything. Go to [Updating](#updating).

### 1. Get the two files

From [the latest release](https://github.com/amurikurthy/ThingRevived/releases/latest), under **Assets**:

| File | For | Get it on |
|---|---|---|
| `ThingRevived-…-terbium.zip` | the Car Thing. Leave it packed | the computer |
| `ThingRevived-….apk` | the phone | the phone |

Both have to be from the same release.

### 2. Put the Car Thing into USB mode

The top edge has five buttons. The four large ones are presets 1 to 4, counted from the left.

1. Unplug the Car Thing.
2. Hold **preset buttons 1 and 4**.
3. While you hold both, plug it into the computer. Use a port on the computer itself, not a hub.
4. Let go after a few seconds.

**The screen stays black. That is right.** If Spotify's logo comes up, unplug it and try again.

### 3. Flash the ZIP with Terbium

[**Terbium**](https://terbium.app) is a free website that writes software to the Car Thing from the browser. Open
**[terbium.app](https://terbium.app)** in Chrome or Edge.

1. Press **Begin**, then **It's plugged in**.
2. Press **Connect device**. In the browser's window, pick **GX-CHIP** and connect.
3. Terbium asks a second time, because the device comes back under a new name. Press **Select device** and pick
   **Superbird**.
4. Under **Choose your firmware**, take the last choice, **Local archive**, and choose the ZIP from step 1. Press
   **Continue**.
5. Press **Flash firmware**. Leave the cable in and the tab open until it says **Flash complete**.
6. Unplug the Car Thing and give it power again, this time **without holding anything**.

After a moment it shows **Connect your phone**:

<img src="docs/screens/pair.png" width="480" alt="The first screen: Connect your phone, with three steps">

*The device isn't in the list?* Press **Don't see your device?** in Terbium. Windows and Linux need a one-time setup that
it gives you there. A Mac needs none.

### 4. Install the app on your phone

1. On the phone, open the `.apk` that you downloaded.
2. Android asks whether your browser or file app may install apps. Allow it, and go back.
3. Press **Install**. Play Protect may say that it doesn't know the developer.

**If Android refuses because the developer isn't verified:** Google is bringing in a rule for apps whose developer isn't
registered with it, and this one isn't. It reaches the whole world in steps
[from January 2027](https://developer.android.com/blog/posts/android-developer-verification-2027). You can allow such apps
yourself, but the first time that takes **24 hours**:

1. Turn on **Developer options**, if you never have. [Google's own steps](https://support.google.com/android/answer/17588095)
   say how.
2. Open **Settings, System, Developer options**, turn on **Allow apps from unverified developers**, and follow what it says.
3. A day later, confirm it, open the `.apk` again and press **Install anyway**.

Installing from a computer with
`adb install` [stays as it was](https://developer.android.com/developer-verification/guides).

### 5. Connect the two

Have the Car Thing on and near the phone.

1. Open **ThingRevived** on the phone and press **Connect the Car Thing**.
2. Allow what Android asks, and pick **ThingRevived** from the list.
3. Both screens show a number. If it is the same, accept it on the phone and press **Codes match** on the Car Thing.
4. In the app, under **Permissions**, press **Fix** beside whatever isn't **On**.
5. For **Notification access**, Android may first say *restricted setting*, because the app isn't from a store. Close that
   message, press **Open App info**, tap the three dots at the top, choose **Allow restricted settings**, go back, and press
   **Fix** once more.

<table>
  <tr>
    <td width="50%" valign="top"><img src="docs/screens/phone-connect.png" alt="The phone app at its first start, with the button Connect the Car Thing"><br><b>1.</b> The app at its first start</td>
    <td width="50%" valign="top"><img src="docs/screens/phone-permissions.png" alt="The list of permissions in the phone app, each with a Fix button"><br><b>4.</b> The permissions, before any is given</td>
  </tr>
</table>

### 6. Check that it works

Play a song on the phone. Within a few seconds the Car Thing shows it, with its cover. Press the button with the lines and
the note for lyrics, and turn the knob for the volume.

That's all. From now on, give the Car Thing power near the phone and it connects by itself.

- **Pop-ups:** at first only your text messages do. Choose more under **On the Car Thing** in the app.
- **Weather:** pick your town on the Weather page.
- **Your playlists, search and "play on"** need one more step, below.

## Your Spotify library

The player, covers, lyrics and controls work without this. For your playlists, albums, liked songs, search and choosing
which device plays, Spotify wants a sign-in through an app ID. A personal app ID may have
[five users at most](https://developer.spotify.com/blog/2026-02-06-update-on-developer-access-and-platform-security), so
there can't be one for everybody. You make your own once, for free. Spotify asks that its owner has Premium.

1. In the phone app, press **Open Spotify's developer page**, sign in, and create an app. Any name will do.
2. Tick **Web API**. Under **Redirect URIs**, add `https://amurikurthy.github.io/ThingRevived/` (the app copies it for you),
   press **Add**, then **Save**.
3. Copy the app's **Client ID** into the phone app. It never needs the client secret.
4. Press **Link Spotify**, and **Agree** on Spotify's page.

Spotify ends such sign-ins [after six months](https://developer.spotify.com/blog/2026-06-18-refresh-token-expiration). The app
then asks you to approve it again.

## Updating

Nothing is flashed again.

1. **The phone app updates itself**, from 0.3.7 on. It looks for a new version every few hours, and puts it in while the Car
   Thing is off, or once nothing has played for ten minutes and the phone's screen is off. To have it at once, open the app
   and press **Update this app**. The switch **Update this app by itself** turns this off.
2. **The Car Thing** gets its part when you say so: press **Update the Car Thing** in the app, or **Install** under Settings on
   the Car Thing. Keep it plugged in and near the phone.

**From 0.3.6 or before**, press **Update this app** yourself this once. Android asks whether ThingRevived may install apps, if you
haven't allowed that before, and then whether to update.

Android has the last word. If it wants a tap for a version, a silent notification leads to its question. It takes only
versions signed with this project's key. Where Google's rule for unregistered developers is in force, it
[turns updates down too](https://developer.android.com/developer-verification/guides/faq), unless you
[allowed such apps](#4-install-the-app-on-your-phone) and left that on. You can always open the new `.apk` from
[the releases](https://github.com/amurikurthy/ThingRevived/releases/latest) by hand.

The Car Thing's update goes over Bluetooth while the music plays. The Car Thing takes only updates that carry this project's signature, puts them
into a second copy of its system, and checks every file before it restarts. If the new version doesn't start, the one before
comes back by itself.

From ThingRevived 0.1 or 0.2, flash the ZIP once, as above. Your pairing and settings stay.

## Going back to Spotify's software

[Terbium](https://terbium.app) can put it back: do steps 2 and 3 again, and choose **Factory Reset to Spotify** in the
list instead of the ZIP.

If you want back exactly what is on your Car Thing today, make a copy of it **before** the first flash. Terbium can't do that,
[superbird-tool](https://github.com/thinglabsoss/superbird-tool) can. [How to](docs/INSTALL.md#a-copy-of-what-is-on-it-now)

## Privacy

- **There is no account, no server and no tracking.** The phone asks Spotify, the lyrics service
  [LRCLIB](https://lrclib.net), [Open-Meteo](https://open-meteo.com) for weather, MusicBrainz for some covers and GitHub for new versions, and
  hands over the answers.
- **What your notifications say** goes to the Car Thing and nowhere else. It is never saved or logged.
- **The app never asks for** your location, contacts, messages, call list or files.
- **The Car Thing has no internet connection** of its own. It can only ask the phone the questions on
  [a fixed list](docs/PLAN.md#the-link).

[What each permission is for](docs/INSTALL.md#permissions)

## What it can't do

- **Play sound.** The Car Thing has no speaker. The music stays on your phone, car or speakers.
- **Work fully with an iPhone.** It can pair as a simple remote: the song, play, pause and skip.
- **List the songs of playlists that Spotify makes**, such as Discover Weekly. Spotify hides them from apps. Playing and
  shuffling them works. Its own song radio and an artist's top songs are closed too.
- **Follow lyrics exactly on another device.** When a song plays somewhere else, the player sees a pause or a jump made
  there after a few seconds, but the lyrics may run on until the next song.
- **Be controlled by voice.** Spotify's rules for apps don't allow it.

## Help and more

| | |
|---|---|
| [Help with installing](docs/INSTALL.md) | When a step goes differently, permissions, and a backup |
| [What changed](docs/CHANGES.md) | Version by version |
| [What was tested](docs/TESTED.md) | And what wasn't, with the measurements |
| [Building and releases](docs/BUILDING.md) | From source to a signed release, and how it is put together |
| [How the link works](docs/PLAN.md) | Between the phone and the Car Thing |
| [Working over USB](docs/USB.md) | A login on the Car Thing, for developers |

Found a problem? [Open an issue](https://github.com/amurikurthy/ThingRevived/issues). **Look at the report** at the end of the
phone app helps, and has no song names, sign-ins or messages in it.

## Licence

This project's own work is [GPL-3.0](LICENSE), and it builds on work by others: [credits and sources](NOTICE.md). The
flashable ZIP also holds firmware that belongs to Amlogic, Spotify and Broadcom, which this licence doesn't cover.

Not made, approved or supported by Spotify.
