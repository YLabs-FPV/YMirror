# YMirror desktop sender — brief for the implementer

You are building a desktop program that captures a screen, encodes it as H.264
with the machine's hardware encoder and sends it over the network to **YMirror**,
a program on a Raspberry Pi that feeds it into DJI Goggles Integra over USB.
Today that job is done by OBS streaming RTMP to the Pi; this replaces OBS.

Read `LINK_PROTOCOL.md` next to this file (in `docs/`) first. It is the whole interface to
the Pi, and it is fixed: if something in it seems wrong or missing, say so
rather than changing it, because an Android app is built to the same document.

## 1. Scope

- Rust. Windows and macOS are required, Linux is welcome.
- Machines with a discrete GPU and machines with only an integrated one.
- Lives in a new directory `desktop/` of the YMirror repository, as a Cargo
  package of its own with its own `Cargo.lock`, the way `bridge/` is. There is
  no workspace at the root: `bridge/` is the Pi program, it only builds on
  Linux and is being worked on separately. The Android app will go in
  `android/`, and the documents are in `docs/`.
- Outside `desktop/`, change only two files: add `desktop:build`, `desktop:run`,
  `desktop:test`, `desktop:lint`, `desktop:fmt` and `desktop:fmt-check` tasks to
  `mise.toml`, shaped like the `bridge:` ones and added to the `lint` task's
  `depends`; and add `desktop/Cargo.toml` to `rust-analyzer.linkedProjects` in
  `.vscode/settings.json`.
- First a command-line program. The UI comes later (§7) and is decided: Tauri 2
  with Svelte 5, TypeScript and Tailwind, the stack of the owner's other
  project. So build the sender as a library with the command line as a thin
  front end on it; the Tauri app will be a second front end on the same
  library. The library reports status through events or a channel, never by
  printing.

Development hardware: a Windows PC (i5-11400 with UHD 730 graphics, RTX 4070)
and a MacBook Air M3.

## 2. What the Pi and the goggles need from the stream

The goggles' decoder is strict. The Pi rewrites slice headers and replaces the
parameter sets with the ones the goggles expect, but it cannot change the
picture data, so the encoder has to be configured to match:

| Requirement                                          | Why                                                |
| ---------------------------------------------------- | -------------------------------------------------- |
| 1920×1080, progressive, 4:2:0 8-bit                  | fixed by the goggles                               |
| 60 fps (30 probably works)                           |                                                    |
| High profile, CABAC                                  | picture data is parsed as such                     |
| 8×8 transform enabled                                | same                                               |
| exactly 1 reference frame                            | more and the picture freezes after the first frame |
| no B-frames                                          |                                                    |
| one slice per picture                                |                                                    |
| no weighted prediction                               | P-frames smear otherwise                           |
| chroma QP offsets 0                                  | colours drift otherwise                            |
| deblocking filter on, with offsets 0                 | the offsets are dropped by the Pi                  |
| no scaling matrices, no constrained intra prediction |                                                    |
| SPS and PPS in front of every keyframe               | `LINK_PROTOCOL.md`                                 |
| 1.5–9 Mbps                                           | the range known to work                            |

Two things the Pi tolerates, because the first hardware encoders tested do them:
an SPS that declares more reference frames than are used (NVENC declares 2), as
long as every slice predicts only from the picture before it; and
`pic_order_cnt_type = 0` (VideoToolbox) as well as 2.

The Pi checks all of this and reports what is wrong in a Notice message. Show
those to the user.

Known to work, as x264 options:

```
bframes=0 ref=1 slices=1 sliced-threads=0 weightp=0 psy=0 chroma-qp-offset=0
aud=0 repeat-headers=1 scenecut=0 deblock=0:0 cabac=1 8x8dct=1
```

Hardware encoder results, with the ffmpeg arguments in §4: NVENC (RTX 4070),
Quick Sync, VideoToolbox (M3) and MediaCodec (Pixel 6) all pass the Pi's check
and were seen playing on the goggles. AMF is untested (no such hardware). x264
is the fallback that must always work.

## 3. Design

```
desktop/
  src/
    link        LINK_PROTOCOL.md: messages, connection, reconnecting
    backend     capture + encode behind one trait
    sender      ties them together: dropping, keyframes, bitrate
    lib.rs      all of the above, with no printing and no argument parsing
    main.rs     the command line: arguments in, the library's events printed
```

The trait every backend implements, in spirit:

```rust
trait Backend {
    /// Starts capturing and encoding. Pictures come out as whole access
    /// units, Annex B, with SPS and PPS ahead of each keyframe
    fn start(settings: &Settings) -> Result<Self>;
    fn next_picture(&mut self) -> Result<Picture>;   // data, keyframe, captured_at
    /// False when the backend can't; the sender then relies on a short
    /// keyframe interval
    fn request_keyframe(&mut self) -> bool;
    fn set_bitrate(&mut self, bits_per_second: u32) -> bool;
}
```

Rules for the sender, whatever the backend:

- **Never queue.** Latency matters more than completeness. Keep at most one
  picture waiting for the socket. If the socket can't take a picture now, drop
  it, keep dropping until the next keyframe, and ask the backend for one.
- A small socket send buffer (around 256 KB), so little is committed during a
  stall. `TCP_NODELAY` on.
- On `NeedKeyframe` from the Pi: `request_keyframe()`.
- After any dropped picture the next one sent must be a keyframe.
- Lower the bitrate when pictures are dropped or the Pi's "skipped" count grows;
  raise it again slowly. This can wait for a later milestone.
- Reconnect forever, a couple of seconds apart, when the Pi is unreachable or
  the connection ends. Keep the backend running or restart it, whichever is
  simpler, but the first picture after reconnecting is a keyframe.
- Print the Pi's Status changes and Notices.
- Ctrl+C stops cleanly and kills any child process.

## 4. First backend: ffmpeg as a child process

Gets every platform and encoder working with little code. ffmpeg must be on the
`PATH` (later: shipped with the app).

**Getting whole pictures out of ffmpeg.** Have it write FLV to stdout
(`-f flv -flvflags no_duration_filesize -flush_packets 1 pipe:1`), not raw H.264.
In a raw stream a picture is only known to be complete when the next one
begins, which costs a frame of latency; an FLV tag is exactly one picture with
its length up front. The Pi does the same: `bridge/src/input/flv.rs` in the repository
is a 130-line FLV reader you can copy into `desktop/` and adapt. In short:

- 9-byte file header + 4 bytes, then tags: type (9 = video), 24-bit big-endian
  data size, timestamp, stream id (11 bytes), the data, then 4 bytes repeating
  the size.
- Video data: one byte frame type/codec (low nibble 7 = AVC), one byte packet
  type (0 = decoder configuration, 1 = NAL units), 3 bytes composition time.
- Packet type 0 is an `AVCDecoderConfigurationRecord` holding SPS and PPS and
  the size of the NAL length prefix. Keep them: they must be put in front of
  every keyframe you send.
- Packet type 1 is NAL units each prefixed by a big-endian length. Turn them
  into Annex B (start code `00 00 00 01`) for the Picture message.

**Capture.** Starting points, to be checked against the installed ffmpeg
(`ffmpeg -h filter=ddagrab`, `ffmpeg -f avfoundation -list_devices true -i ""`):

- Windows: `-f lavfi -i ddagrab=framerate=60:output_idx=0` (Desktop
  Duplication, frames on the GPU). For encoders that need system memory or a
  different size add `hwdownload,format=bgra,scale=1920:1080,format=nv12`.
- macOS: `-f avfoundation -framerate 60 -capture_cursor 1 -pixel_format nv12
-i "<screen device index>:none"`, scaled to 1920×1080. Needs the Screen
  Recording permission.
- Linux: `x11grab` or `kmsgrab`; Wayland needs PipeWire and can wait.

The output is always 1920×1080 at 60 fps; scale (keeping the aspect ratio, with
black bars) when the display differs.

**Encoder arguments.** Unverified starting points; confirm each option exists
with `ffmpeg -h encoder=<name>`:

```
libx264            -preset veryfast -tune zerolatency -profile:v high -pix_fmt yuv420p
                   -x264-params bframes=0:ref=1:slices=1:sliced-threads=0:weightp=0:psy=0:chroma-qp-offset=0:aud=0:repeat-headers=1:scenecut=0:deblock=0,0:cabac=1:8x8dct=1
h264_nvenc         -preset p4 -tune ull -profile:v high -rc cbr -bf 0 -refs 1 -slices 1 -coder cabac -aud 0
h264_qsv           -preset veryfast -profile:v high -bf 0 -refs 1 -slices 1 -async_depth 1 -look_ahead 0
h264_videotoolbox  -profile:v high -coder cabac -bf 0 -realtime 1
all of them        -b:v 6M -maxrate 6M -bufsize 1M -g 60
```

Only the x264 line has been run through the Pi's check (accepted). x264's
`ultrafast` preset turns CABAC and the 8×8 transform off, which is why the
parameters set them explicitly.

Choose the encoder with a flag, defaulting to hardware where one is confirmed
to work and x264 otherwise.

An encoder being listed by ffmpeg does not mean it opens. On the development PC,
ffmpeg 9.0.2 refused NVENC because the Nvidia driver was older than that build
requires ("Required: 13.1 Found: 13.0"), and Quick Sync because no Intel
graphics device was active ("Error creating a MFX session: -9"). So `auto`
probes each candidate by really encoding a few frames at start, and falls back
to the next one, ending at x264, saying which it chose and why.

**Limits of this backend.** ffmpeg can't be asked for a keyframe or a new
bitrate while running. So `request_keyframe()` returns false and the keyframe
interval is one second (`-g 60`), as `LINK_PROTOCOL.md` requires of such a
sender. Changing the bitrate means restarting ffmpeg; that is acceptable.

## 5. Testing without the Pi

The Pi's listener exists (`ymirror` waits for senders on port 9735 by default),
but the Pi and the goggles are not at your desk, so build a small stand-in receiver in `desktop/` (a second binary or a test helper) that:

- accepts a connection and speaks the Pi's side of `LINK_PROTOCOL.md`;
- writes the pictures it receives to an `.h264` file;
- can send `NeedKeyframe`, Status in each state and a Notice on request;
- can stop reading for a few seconds, to exercise the dropping logic.

The `.h264` file is how the stream gets validated: the owner copies it to the Pi
and runs `ymirror --input capture.h264 --port /tmp/dry.bin --once`, which prints
`source accepted` or every rule the stream breaks.

Unit-test the message encoding against the test vectors in `LINK_PROTOCOL.md`,
the FLV reader, and the dropping rules (they should be testable without a
socket or a child process).

## 6. Command line

```
ymirror-send [options]

  --pi <host[:port]>     where ymirror runs (port 9735)
  --display <n>          which screen (the primary one)
  --encoder <name>       auto, x264, nvenc, qsv, videotoolbox (auto)
  --bitrate <mbps>       (6)
  --fps <n>              (60)
  --name <text>          how this sender names itself to the Pi (the host name)
  --list                 show the displays and the encoders that are available
```

## 7. Milestones

1. **Link and stand-in receiver.** Messages, test vectors, a sender that plays
   a prepared FLV file to the receiver.
2. **ffmpeg backend on Windows** with x264, then NVENC and Quick Sync. Capture
   file validated on the Pi.
3. **ffmpeg backend on macOS** with VideoToolbox.
4. **Robustness:** dropping under a stalled socket, reconnecting, clean exit.
5. **Against the real Pi.** Measure latency.
6. mDNS discovery of `_ymirror._tcp`; bitrate adaptation.
7. **The Tauri app:** a tray icon and a small window with display, Pi, encoder,
   bitrate, start/stop and the Pi's status and notices. Closing the window
   leaves the tray icon and the stream running.
8. **Native backends**, which is where low latency and keyframes on demand come
   from: Windows Graphics Capture + Media Foundation hardware encoders (one API
   for Nvidia, AMD and Intel), ScreenCaptureKit + VideoToolbox on macOS. Do not
   start these before 1–5 are done and the hardware encoder results are in.

Stop after each milestone and report what works, what was verified and how, and
what wasn't.

## 8. Conventions of this repository

- Small modules, each with its tests in a sibling `name.test.rs` included with
  `#[cfg(test)] #[path = "name.test.rs"] mod tests;`.
- Doc comments say what a thing is for and why, in plain sentences. No comments
  that restate the code.
- `cargo fmt`, and `cargo clippy --all-targets -- -D warnings` clean.
- Few dependencies; `anyhow` for errors is already in use.
- Log lines are prefixed by their subject: `[pi]`, `[video]`, `[capture]`.
