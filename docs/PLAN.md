# How it works: the phone app, the link and updates

## The idea

The Car Thing has no way onto any network. An Android app on the phone does the asking, and the Car Thing
gets only the answers. (Version 0.1 went online over the phone's Bluetooth tethering. That is gone.)

- The Car Thing keeps everything that has to feel quick: drawing, the knob, the lists, the covers it
  has already seen, and the timing of lyrics.
- The phone keeps everything that has to do with accounts: the Spotify sign-in, the tokens and the
  requests. The Car Thing holds no token when the app is used.

## The link

One Bluetooth serial channel (RFCOMM), encrypted, between two paired devices. The Car Thing offers it
and the app opens it. Messages go in pieces of at most 4 KB, so that a press of Pause overtakes a cover
that is on its way. Each side can ask, answer and tell.

The Car Thing asks **by name**, and the app decides which address that is. There is no way to ask for an
address, so the app can't be used as an internet connection.

| Asked | What the app does |
|---|---|
| `now`, `devices`, `queue`, `play`, `pause`, `resume`, `next`, `previous`, `seek`, `shuffle`, `repeat`, `volume`, `transfer`, `save`, `saved` | Spotify's player and likes. Pause, resume, next, previous and seek go straight to the Spotify app on the phone when it plays there, which is quicker than going through the internet |
| `library.*`, `artist.albums`, `artist.songs`, `song.like`, `open`, `songs`, `search` | Spotify's library and search |
| `cover`, `cover.now`, `cover.search` | A picture from Spotify's picture addresses only, cut to the size it is drawn at; the picture the phone's player shows; or a search at MusicBrainz |
| `lyrics.search`, `lyrics.get` | LRCLIB |
| `weather`, `town` | Open-Meteo, for a town that was typed in on the Car Thing. The phone's location is never used |
| `player.queue` | What comes next in the phone's own player |
| `update.part` | A piece of the update that the app brought along |
| `call` | Answer, decline or end a call that the Car Thing was told about |

Without being asked, the app tells the time and time zone, its battery, whether it is online and linked,
the song that is on in any player, notifications from the chosen apps, how many wait in all, calls, and which version of the Car Thing's
system it brought along. The Car Thing tells it when to link or unlink, and passes on presses for the
phone's player.

## Staying connected

- The Car Thing calls the phone over Bluetooth when it starts, and every 20 seconds while there is no
  answer. Before 0.3 it waited to be found, and the app had stopped looking.
- Android knows the Car Thing as the app's companion device, so that call starts the app, also after a
  restart of the phone. The app then opens the link.
- If no player is there, the app starts Spotify's own service for media controllers, as a car does. If no
  song shows up within five seconds, it opens Spotify. A switch in the app turns this off.
- While connected, the app runs as a foreground service of the kind for connected devices, with a quiet
  notification. It ends three minutes after the Car Thing has gone.
- Each side notices within half a minute if the other is gone, and the app then tries again.

## What Spotify allows

| Way | What it gives | Used |
|---|---|---|
| The media session that every Android player shows | Song, cover, position and controls. From Spotify also shuffle, loop, like and what comes next, if it offers them | Yes, with nothing linked |
| Spotify's library through Android's media browser | Nothing: Spotify lets only apps it has approved look around | Only to wake it |
| Spotify's App Remote library for apps | Control of the app. Needs a registered app too, and is not free software | No |
| Spotify's Web API with a person's own app ID | Playlists and their songs, albums, search, likes, devices. Since December 2026 also the songs of playlists that others made. Not those of playlists that Spotify made | Yes, if linked |
| Another app's ID, or Spotify's own | | Never |

## Updates

`env, boot_a, root_a, boot_b, root_b, data`: there are two copies of the system, and one runs. `data` is
shared and never touched by an update.

1. The phone app carries one file. It names every file of the new system with its SHA-256, brings those that
   differ from the versions before, and its list is signed with Ed25519. `app/src/update.rs` has the format.
2. The Car Thing asks for it piece by piece, goes on where it stopped if the link drops, and checks the
   signature with the key it was built with.
3. A service of its own copies the running system to the other half, makes that match the list, writes it
   out, and reads every file back from the storage.
4. Only then is the boot loader told to try the other half, twice at most. A start counts as good once the
   first picture is up and the radio runs. If that doesn't happen within two and a half minutes, or it never
   gets that far, the boot loader goes back to the half that worked, and the Car Thing says so.

An update that isn't newer, isn't whole, isn't signed, or was made for another layout is refused before
anything is written.

## What came from WispOS, and what did not

[WispOS](https://github.com/picovrfbt/WispOS) has the most features of the projects for this device. Its
feature list was compared with ours in December 2026. Nothing was copied from it: what is here was
written new, in this project's own interface.

**In:** any player on the phone, calls and notifications as pop-ups, a page with every unread notification, preset buttons that open pages or
control playback, updates over Bluetooth, and the phone's battery. Weather, synced lyrics, automatic brightness
and a clock screen were here already.

**Out:**

- **Navigation and maps.** Not wanted here.
- **Drive Mode and visualizers.** They need the phone's location or its sound, and draw all the time.
- **Voice control.** Spotify's rules for apps don't allow it.
- **Lyrics word by word.** The free lyrics service rarely has them.
- **Settings backup and add-ons.**
- **Its Spotify sign-in.** This project only signs in with a person's own app ID.
