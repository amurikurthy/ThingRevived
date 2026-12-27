# Credits and licences

ThingRevived's own code (`app/`, `phone/`, `docs/`, build scripts) is GPL-3.0-only. See `LICENSE`.

| Part | From | Licence |
|---|---|---|
| Kernel patches, device tree and config in `os/kernel/`; device bring-up scripts and partition layout in `os/` | [yocto-superbird](https://github.com/JoeyEamigh/yocto-superbird) by Joey Eamigh | kernel files GPL-2.0, the rest MIT |
| Linux 7.0.2 | [kernel.org stable](https://github.com/gregkh/linux) | GPL-2.0 |
| Bootloader (built, not copied here) | [superbird-uboot](https://github.com/ThingLabsOSS/superbird-uboot) by ThingLabsOSS | GPL-2.0-or-later |
| Boot image signing tool (fetched at build time) | [superbird-fip-tools](https://github.com/ThingLabsOSS/superbird-fip-tools) by ThingLabsOSS | MIT |
| Interface toolkit; `app/src/kms.rs` follows its linuxkms backend | [Slint](https://slint.dev) | GPL-3.0-only option |
| Slint's FemtoVG renderer with one change, in `app/vendor/femtovg-renderer/` | [Slint](https://slint.dev) | GPL-3.0-only option, texts beside it |
| Words for swipe typing, `app/src/words.gz` | [SCOWL](http://wordlist.aspell.net) by Kevin Atkinson and others, cut to 70,000 words | free to use and change, `app/src/words.LICENSE` |
| Arm Trusted Firmware 2.14 with three patches, in the boot loader | [Arm](https://github.com/ARM-software/arm-trusted-firmware), as built by superbird-fip-tools | BSD-3-Clause |
| The system in the ZIP | [Ubuntu 24.04](https://ubuntu.com), cut down | each package's own, in `/usr/share/doc` in the system |
| Rust libraries in the Car Thing's app | listed with their versions in `app/Cargo.lock` | each its own, on [crates.io](https://crates.io) |
| Fonts | Inter (OFL-1.1), Droid Sans Fallback (Apache-2.0) | as named |

The phone app contains no library. Building and testing it fetches Android's own classes as packed by
[Robolectric](https://robolectric.org) (Apache-2.0 and MIT) and Google's R8 (BSD-3-Clause). None of that is in the app.

## In the flashable ZIP, and not ours

These parts belong to others. The GPL and this project's licence don't cover them, and nobody here can give
permission for their use. They are not in this repository, and the APK holds none of them.

| Part | Whose | Where the build gets it |
|---|---|---|
| First boot stage, memory and power firmware, in `superbird-boot.bin` | Amlogic, the first signed by Spotify | superbird-fip-tools |
| Signature data, in `superbird-boot.bin` | Spotify, which published it with its boot loader | superbird-fip-tools |
| `BCM20703A2.hcd`, the Bluetooth chip's firmware, in `thingrevived.img` | Broadcom | yocto-superbird |

If one of these is yours and you want it gone, please open an issue.

## Source of what is in the ZIP

This repository holds the app, the kernel's patches and options, and the scripts that build the rest.
`os/scripts/versions.sh` names the exact revision of Linux, the boot loader and the signing tool. The exact version of
every Ubuntu package is in `/usr/share/thingrevived/packages.txt` in the system, and its source is on
[Launchpad](https://launchpad.net/ubuntu/noble/+source).

## Services

Asked for while it runs: lyrics from [LRCLIB](https://lrclib.net) and, credited on screen, forecasts by [Open-Meteo](https://open-meteo.com)
(CC BY 4.0).

Ideas, not code, came from [Nocturne](https://github.com/usenocturne/nocturne),
[WispOS](https://github.com/picovrfbt/WispOS), [Mira](https://github.com/mira-thing/mira-releases)
and [bridgething](https://github.com/JoeyEamigh/bridgething).

## MIT notice for the files from yocto-superbird

Copyright (c) 2026 Joey Eamigh

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
associated documentation files (the "Software"), to deal in the Software without restriction,
including without limitation the rights to use, copy, modify, merge, publish, distribute,
sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT
NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

"Spotify" and "Car Thing" are trademarks of Spotify AB. This project is not affiliated with
Spotify.
