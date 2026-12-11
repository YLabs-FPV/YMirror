<div align="center">

<img src="desktop/ui/public/logo.svg" alt="YMirror" width="96" height="96" />

# YMirror

**Your screen, inside your goggles.**

Mirror your Android phone or your computer to DJI Goggles 2 and Goggles
Integra over a USB cable - no extra hardware, no modified firmware.

[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-2563eb.svg?style=flat-square)](LICENSE)
[![Android 10+](https://img.shields.io/badge/Android-10%2B-3ddc84?style=flat-square&logo=android&logoColor=white)](android/)
[![Windows and macOS](https://img.shields.io/badge/desktop-Windows%20%7C%20macOS-3d8bff?style=flat-square)](desktop/)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-b7410e?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Built with Kotlin](https://img.shields.io/badge/built%20with-Kotlin-7f52ff?style=flat-square&logo=kotlin&logoColor=white)](https://kotlinlang.org)

</div>

---

## What it does

The goggles have a simulator mode, DJI Virtual Flight, where they show video sent
to them over USB instead of the air unit's feed. YMirror uses it to put any
screen in front of your eyes:

- **Android app** - casts your phone's screen. Plug the phone into the goggles'
  USB-C port, tap Start casting and open Virtual Flight on the goggles.
- **Desktop app** - casts a screen of your Windows PC or Mac, from a small window
  with a tray icon, or from the command line. It uses the computer's hardware
  encoder: NVIDIA NVENC, Intel Quick Sync or Apple VideoToolbox, with x264 as
  a fallback.

Watch videos, follow a tutorial, or check your phone without taking the goggles
off. The goggles go back to normal by themselves when casting stops.

## Supported goggles

| Goggles             | Android app | Desktop app |
| ------------------- | :---------: | :---------: |
| DJI Goggles 2       |     ✅      |     ✅      |
| DJI Goggles Integra |     ✅      |     ✅      |

_Other DJI goggles haven't been tried and aren't supported._

> [!NOTE]
> YMirror is an independent project. It is not affiliated with, endorsed by
> or sponsored by DJI.

## What you need

**For the Android app:**

- **A phone with Android 10** or newer.
- **A USB-C to USB-C data cable** between the phone and the goggles.

**For the desktop app:**

- **Windows 10 / 11 or macOS.**
- **[FFmpeg](https://ffmpeg.org/download.html)** on the `PATH`. On Windows,
  `winget install Gyan.FFmpeg` installs it.
- **On Windows, DJI Assistant 2 installed** - its USB driver is the only way to
  reach the goggles there.
- **A USB-A port and a USB-A to USB-C data cable.** The link has to be USB 2.0
  high speed or better; YMirror says so if it isn't.

## Getting started

> [!IMPORTANT]
> YMirror started as a proof of concept and was never meant to be released. After
> some requests, here it is - working, but not polished. There are no ready-made
> downloads yet, so compile the apps yourself (see [Building from source](#building-from-source)).
> A polished, ready-to-use release may follow in the near future.

Once they're built:

1. Turn on the goggles and open **Menu → More → DJI Virtual Flight**.
2. Plug in the phone or the computer.
3. **Android:** open YMirror, tap **Start casting** and allow the screen
   capture. **Desktop:** pick a display, an encoder and a bitrate, and press
   **Start**.

The picture appears a moment after the goggles accept the connection. To stop,
press Stop or unplug the cable.

## Building from source

Tasks run through [mise](https://mise.jdx.dev), which also installs the
toolchains (Rust, Node, pnpm, Java):

```sh
# The desktop app
mise run desktop:ui:dev     # the window, for development
mise run desktop:ui:build   # the installer for this machine
mise run desktop:run        # the command line sender; add -- --help for options

# The Android app
mise run android:build      # debug APK in android/app/build/outputs/apk
mise run android:install    # build and install on the connected phone

# Checks
mise run lint
mise run desktop:test
mise run android:test
```

The Android app also needs the Android SDK: install Android Studio, or point
`ANDROID_HOME` at an SDK. `mise tasks` lists everything else.

Planning to contribute? See [CONTRIBUTING.md](CONTRIBUTING.md) for the dev setup
and how to submit changes.

## Repository layout

| Path          | What's inside                                                          |
| ------------- | ---------------------------------------------------------------------- |
| `android/`    | The Android app (Kotlin, Jetpack Compose)                              |
| `desktop/`    | The desktop sender (Rust): screen capture, encoding, USB, command line |
| `desktop/ui/` | The desktop app's window and tray icon (Tauri, Svelte)                 |
| `docs/`       | How the goggles take video over USB, for anyone writing a sender       |

## Acknowledgements

**The idea**

- [**fpv-wtf/voc-poc #15**](https://github.com/fpv-wtf/voc-poc/issues/15): where feeding video into the goggles through the simulator mode was first suggested.

**DJI protocol**

- [**samuelsadok/dji_protocol**](https://github.com/samuelsadok/dji_protocol): documentation of the DJI DUML protocol.
- [**NuclearSquirrel**](https://github.com/xNuclearSquirrel): for helping clear up a question about the protocol during the reverse engineering.
- [**Ammaar-Alam/g2-bridge**](https://github.com/Ammaar-Alam/g2-bridge): the goggles' PC USB interface and its limits, which the desktop app uses.

**Built with**

- [**Rust**](https://www.rust-lang.org) and [**nusb**](https://github.com/kevinmehall/nusb): the desktop sender and its USB access.
- [**FFmpeg**](https://ffmpeg.org): capturing and encoding the desktop screen.
- [**Tauri**](https://tauri.app), [**Svelte**](https://svelte.dev), [**Tailwind CSS**](https://tailwindcss.com) and [**Lucide**](https://lucide.dev): the desktop app.
- [**Kotlin**](https://kotlinlang.org) and [**Jetpack Compose**](https://developer.android.com/compose): the Android app.

## License

YMirror is free software, licensed under the **GNU General Public License
v3.0**. See [`LICENSE`](LICENSE) for the full text.

Copyright © 2026 YarosFPV
