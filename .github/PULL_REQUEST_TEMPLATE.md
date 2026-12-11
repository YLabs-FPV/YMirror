<!-- Thanks for contributing! See CONTRIBUTING.md for the ground rules. -->

## What does this change?

<!-- A short description of the change and the "why". Link any related issue. -->

Closes #

## Hardware testing

<!-- Changes to what reaches the goggles MUST be tested with real goggles before merge. -->

- [ ] This change affects what reaches the goggles and was tested with real goggles
- [ ] This change is docs only (no hardware testing needed)

**Tested on:**

- App: <!-- Android app / desktop app / ymirror-send -->
- Goggles and firmware: <!-- Goggles Integra, 01.09.00.00 -->
- Phone or computer: <!-- model and Android version, or OS, GPU and encoder -->
- What I verified:

## Checklist

- [ ] `mise run lint`, `mise run desktop:test` and `mise run android:test` pass
- [ ] Follows the style of the surrounding code (`rustfmt`, Prettier, Android lint)
- [ ] Docs updated if behaviour changed
- [ ] If AI-assisted: I have personally verified the change on real hardware
