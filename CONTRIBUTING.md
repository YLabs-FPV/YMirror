# Contributing to YMirror

Thanks for your interest - contributions are welcome, whether that's code, docs,
or simply reporting how YMirror behaves with your goggles, phone or computer.

## Ways to help

- **Report your hardware.** Tried YMirror with your goggles, phone or computer?
  Tell us how it went with the
  [hardware compatibility report](https://github.com/YLabs-FPV/YMirror/issues/new?template=hardware_report.yml).
  It's genuinely useful even when everything works - it's how the list of
  what's known to work grows.
- **Report a bug** with the [bug report](https://github.com/YLabs-FPV/YMirror/issues/new?template=bug_report.yml)
  template. The log helps a lot: **Show log** in the Android app, the log in
  the desktop app's window, or the output of `ymirror-send`.
- **Suggest a feature** with the [feature request](https://github.com/YLabs-FPV/YMirror/issues/new?template=feature_request.yml)
  template.
- **Improve the docs or code** with a pull request (see below).

## The golden rule: test on real hardware

YMirror sends live video to real goggles, and a lot of what matters only shows
up there: timing, the USB link, what the goggles' decoder accepts, how big a
picture they take. **Any change to what reaches the goggles must be tested with
real goggles before it's merged.** In your pull request, say which goggles you
used, with which phone or computer (and encoder), and what you verified.

**AI-assisted contributions are welcome** - use whatever tools help you. The same
rule applies without exception: if it changes what reaches the goggles, you must
have run it with real goggles and confirmed it works. Untested, "looks correct"
changes will be asked to prove themselves on hardware first.

Documentation-only changes don't need hardware testing.

## Development setup

Everything runs through [mise](https://mise.jdx.dev), which also installs the
toolchains the project pins (Rust, Node, pnpm, Java). `mise tasks` lists every
task.

To try anything with the goggles, open **Menu → More → DJI Virtual Flight** on
them first; outside it they ignore the video.

### Desktop sender (`desktop/`)

Screen capture, encoding and the USB link to the goggles, in Rust, with a
command line front end. It needs [FFmpeg](https://ffmpeg.org) on the `PATH`, and
on Windows DJI Assistant 2 installed for its USB driver.

```bash
mise run desktop:run        # build and run the command line sender
mise run desktop:run -- --help
mise run desktop:test
```

`--play <file.flv>` sends a prepared video file instead of capturing a screen,
which helps when you're working on the goggles' side rather than the capture.

### Desktop app (`desktop/ui/`)

The window and tray icon, in Tauri and Svelte, on top of the desktop sender.

```bash
mise run desktop:ui:install
mise run desktop:ui:dev     # the app, with hot reload
mise run desktop:ui:check   # type checks
```

### Android app (`android/`)

Kotlin and Jetpack Compose. It also needs the Android SDK: install Android
Studio, or point `ANDROID_HOME` at an SDK. You can open `android/` in Android
Studio too.

```bash
mise run android:install    # build and install on the connected phone
mise run android:test
```

### The protocol

[`docs/GOGGLES_PROTOCOL.md`](docs/GOGGLES_PROTOCOL.md) describes how the goggles
take video over USB, on both paths. If you find out something new about them,
add it there.

## Pull request checklist

- [ ] Changes to what reaches the goggles are **tested with real goggles** (state
      the goggles, the phone or computer, and what you verified).
- [ ] `mise run lint`, `mise run desktop:test` and `mise run android:test` pass.
- [ ] Code follows the style of the surrounding files (`rustfmt` and Clippy for
      Rust, Prettier for the desktop app's interface, Android lint for Kotlin).
- [ ] Docs updated if behaviour changed.
- [ ] Commits are focused and the PR description explains the "why".

## License

By contributing, you agree that your contributions are licensed under the project's
[GPL-3.0](LICENSE) license.
