# Ideas, in the order I would do them

Already in as extras: weather, clock screen, sleep timer, four preset buttons, automatic brightness.

| | Feature | What it needs to work without a companion app |
|---|---|---|
| 1 | Updates from the Car Thing itself | A second system slot and signed releases. The boot loader already knows how to fall back |
| 2 | Covers straight from the phone in Bluetooth-only mode | A picture request over Bluetooth (AVRCP 1.6), which recent phones answer |
| 3 | Next calendar event on the clock screen | A private calendar address, entered once on the phone page |
| 4 | Home Assistant buttons, such as lights | A Home Assistant address reachable from the phone's connection, and a token kept on the device |
| 5 | Two phones, switching to whoever is in the car | Pairing already allows it; the connection order needs a setting |
| 6 | iPhone notifications and caller name | Apple's notification service over Bluetooth LE. Android has nothing like it without an app |
| 7 | Travel time to home or work | A maps service that needs an account key |

Not possible: voice control (Spotify's rules for apps), sound from the Car Thing (no speaker), and
the full song list of playlists that Spotify makes, such as Discover Weekly (not shown to apps).
