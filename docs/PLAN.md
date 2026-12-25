# How 0.2 works: the phone app and the link

What changed from 0.1, and why it is built this way.

## The idea

In 0.1 the Car Thing went online by itself, over the phone's Bluetooth tethering. That needed a switch
on the phone that Android turns off again, and a tether is a whole network for the sake of a few small
answers. Now an Android app on the phone does the asking, and the Car Thing gets only the answers.

- The Car Thing keeps everything that has to feel quick: drawing, the knob, the lists, the covers it
  has already seen, and the timing of lyrics.
- The phone keeps everything that has to do with accounts: the Spotify sign-in, the tokens and the
  requests. The Car Thing holds no token when the app is used.
- Tethering is off unless it is turned on in Settings, and then only stands in when the app isn't there.

## The link

One Bluetooth serial channel (RFCOMM), encrypted, between two paired devices. The Car Thing offers it
and the app opens it. Messages go in pieces of at most 4 KB, so that a press of Pause overtakes a cover
that is on its way. Each side can ask, answer and tell.

The Car Thing asks **by name**, and the app decides which address that is. There is no way to ask for an
address, so the app can't be used as an internet connection.

| Asked | What the app does |
|---|---|
| `now`, `devices`, `queue`, `play`, `pause`, `resume`, `next`, `previous`, `seek`, `shuffle`, `repeat`, `volume`, `transfer`, `save`, `saved` | Spotify's player and likes. Pause, resume, next, previous and seek go straight to the Spotify app on the phone when it plays there, which is quicker than going through the internet |
| `library.*`, `artist.albums`, `open`, `songs`, `search` | Spotify's library and search |
| `cover`, `cover.now`, `cover.search` | A picture from Spotify's picture addresses only, cut to the size it is drawn at; the picture the phone's player shows; or a search at MusicBrainz |
| `lyrics.search`, `lyrics.get` | LRCLIB |
| `weather`, `town`, `radar.list`, `radar.picture`, `map.tile` | Open-Meteo, RainViewer and OpenStreetMap, for a town that was typed in on the Car Thing. The phone's location is never used |
| `call` | Answer, decline or end a call that the Car Thing was told about |

Without being asked, the app tells the time and time zone, its battery, whether it is online and linked,
the song that is on in any player, the chosen notifications, and calls. The Car Thing tells it when to
link or unlink, and passes on presses for players other than Spotify.

## Staying connected

- Android knows the Car Thing as the app's companion device, so it wakes the app when the Car Thing
  connects, also after a restart of the phone.
- While connected, the app runs as a foreground service of the kind for connected devices, with a quiet
  notification. It ends three minutes after the Car Thing has gone.
- Each side notices within half a minute if the other is gone, and the app then tries again.

## What came from WispOS, and what did not

[WispOS](https://github.com/picovrfbt/WispOS) has the most features of the projects for this device. Its
feature list was compared with ours in December 2026. Nothing was copied from it: what is here was
written new, in this project's own interface.

**In:** any player on the phone, calls and notifications as pop-ups, preset buttons that open pages or
control playback, accent colors, and the phone's battery. Weather, synced lyrics, automatic brightness
and a clock screen were here already.

**Out:**

- **Navigation and maps.** Not wanted here.
- **Drive Mode and visualizers.** They need the phone's location or its sound, and draw all the time.
- **Voice control.** Spotify's rules for apps don't allow it.
- **Lyrics word by word.** The free lyrics service rarely has them.
- **Updates over the air, settings backup and add-ons.** Useful, and large enough for a version of
  their own.
- **Its Spotify sign-in.** This project only signs in with a person's own app ID.
