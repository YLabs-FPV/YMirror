# YMirror desktop UI

The Tauri 2 / Svelte 5 / TypeScript / Tailwind front end for the `desktop/`
sender library (see `../src` and `docs/DESKTOP_SENDER.md` §7). A tray icon and
a small window with display, Pi, encoder, bitrate, start/stop and the Pi's
status and notices. Closing the window leaves the tray icon — and any running
stream — up; quit from the tray to actually stop.

```
pnpm install
pnpm tauri dev     # development, with hot reload
pnpm tauri build   # release bundle
pnpm check         # type-check the frontend
```

The Rust side (`src-tauri/`) depends on the `ymirror-send` library crate in
`desktop/` by path; it adds no behaviour of its own beyond wiring that
library's events and commands to the window.

## Recommended IDE Setup

[VS Code](https://code.visualstudio.com/) + [Svelte](https://marketplace.visualstudio.com/items?itemName=svelte.svelte-vscode) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer).
