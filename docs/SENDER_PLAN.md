# Sender apps for ymirror — plan

Goal: replace OBS with apps that capture a screen, encode it with the machine's
hardware encoder and get it to the goggles.

Where this stands:

- Both experiments of §1 are done. x264, NVENC (RTX 4070), Quick Sync,
  VideoToolbox (M3) and MediaCodec (Pixel 6) all show a picture on the goggles
  through the Pi. The goggles also took the encoders' own SPS/PPS, so they do
  not need DJI's (`GOGGLES_PROTOCOL.md` §6.1). AMF is untested.
- The Pi now accepts `pic_order_cnt_type = 0` and encoders that declare more
  reference frames than they use.
- The link of §2 is specified in `LINK_PROTOCOL.md` and the Pi's side of it is
  built, without mDNS.
- The desktop app's brief is `DESKTOP_SENDER.md`. No app exists yet.

The rest of this document is the plan as it was made, before those results.

Decided:

- **Desktop app** in Rust for Windows and macOS, maybe Linux. It sends to the Pi.
  It has to work on machines with a discrete GPU and on ones with only an
  integrated GPU.
- **Android app** fully in Kotlin, sharing no code with the rest. Two modes:
  sending to the Pi over the network, and talking to the goggles directly over
  USB (AOA) with no Pi.
- The link to the Pi is wired today but must hold up over Wi-Fi.

## 1. What decides whether this works

Two things carry most of the risk. Both can be checked before any app code exists.

### 1.1 Can a hardware encoder produce a stream the goggles accept?

ymirror only rewrites slice headers and swaps in DJI's SPS/PPS, so the picture data
must already match what the goggles assume (`compare()` in `bridge/src/h264/params.rs`,
and `GOGGLES_PROTOCOL.md` §6):

| Requirement | x264 | Hardware encoders |
|---|---|---|
| 1920×1080 progressive, High, CABAC | setting | usually a setting |
| 8×8 transform on | setting | often fixed by the driver |
| 1 reference frame, no B-frames | setting | usually a setting |
| one slice per picture | setting | sometimes fixed |
| `pic_order_cnt_type = 2` | default without B-frames | varies by vendor; many use type 0 |
| no weighted prediction, chroma QP offsets 0 | setting | usually already so |
| deblocking offsets 0, no scaling matrices | setting | usually already so |

Which hardware encoders pass is unknown. The picture-order type is the likeliest
failure, and it is fixable on our side: type 0 only adds a field to each slice
header, which the rewriter can drop as long as there is no reordering.

**Experiment A (an hour per encoder, no new code):** encode a clip with each
candidate through ffmpeg and feed it to ymirror in a dry run. It prints exactly
which rules the stream breaks.

```
ffmpeg -i clip.mp4 -c:v h264_nvenc -bf 0 -refs 1 -slices 1 ... out.flv
ymirror --input out.flv --port /tmp/dry.bin --once
```

Candidates, since integrated GPUs count: `h264_nvenc` (Nvidia), `h264_amf` (AMD,
discrete and integrated), `h264_qsv` (Intel integrated), `h264_videotoolbox` (on
an Apple Silicon Mac and, if one is around, an Intel Mac), `h264_vaapi` for
Linux, and a recording from Android's MediaCodec. Streams that pass the check
then need one look on the goggles.

A machine whose encoder fails falls back to x264 in software, which is known to
work. x264 is GPL, which matters if the app is ever distributed.

**Experiment B (an afternoon):** find out whether the goggles need DJI's exact
SPS/PPS at all (§6.1 B of the protocol guide, still unverified). Add a switch that
passes the encoder's own parameter sets through and only strips the extra NAL
units. If that shows a picture, most of the table above stops mattering and
hardware encoders become easy.

This one is worth more now that Android talks to the goggles directly: without
it, the Kotlin app needs its own port of the slice rewriter (`bridge/src/h264`, about
650 lines) to do what the Pi does for everyone else.

### 1.2 Latency over the network

OBS → RTMP → ffmpeg → ymirror works, but RTMP and ffmpeg add buffering, and the
Pi cannot ask the sender for anything. A direct link fixes both (§2).

## 2. The link between sender and Pi

Replace RTMP with a small protocol of our own, on TCP with `TCP_NODELAY`.
ymirror's input is already "parameter sets, then pictures as lists of NAL units"
(`Item` in `bridge/src/input/flv.rs`), so a native listener is a small addition and
removes ffmpeg from the Pi's live path. RTMP stays as a second input for OBS.

Kotlin implements this too, so it is written down as a byte-level spec with test
vectors (like `GOGGLES_PROTOCOL.md`), not defined by a Rust crate.

Senders send what their encoder produces; making it fit the goggles stays on the
Pi, so a sender needs no H.264 code for this mode.

The messages are specified in `LINK_PROTOCOL.md`: Hello, Picture and Alive from
the sender; Welcome, Status, NeedKeyframe and Notice from the Pi.

What the back channel buys:

- **Keyframes on demand.** The Pi asks for one when the goggles enter the
  simulator, after a reconnect and after skipping a backlog. The picture then
  appears at once instead of after a keyframe interval, and the encoder can run
  with no periodic keyframes at all, which removes the bitrate spikes.
- **Status in the app.** "Goggles are in the menu" is visible on the PC instead
  of only in the Pi's log.
- **Backpressure.** Skipped pictures tell the sender to lower the bitrate.

Discovery: the Pi announces `_ymirror._tcp` over mDNS so the app finds it without
an address being typed.

### 2.1 Holding up over Wi-Fi

Start on TCP, built so that a stall costs a short freeze and never growing delay:

- The sender never queues. If the socket cannot take a picture now, the picture
  is dropped, and the next one sent is a fresh keyframe. A small send buffer
  keeps what is already committed short.
- The Pi already skips a backlog to the newest keyframe; with `NeedKeyframe` it
  no longer has to wait for one.
- The sender lowers the bitrate when pictures are dropped or skipped, and raises
  it again slowly.
- Keyframes are the pictures most likely to stall a weak link, so with keyframes
  on demand there are no periodic ones.

Measure this on real Wi-Fi before going further. If freezes are still too
frequent, move the pictures to UDP with the control messages kept on TCP: a lost
packet then costs one keyframe request instead of a stall. That is a bigger job
(splitting pictures into packets, reordering, loss detection), so it waits for
evidence.

## 3. The desktop app (Rust)

Capture and hardware encoding are operating system APIs with nothing in common,
so the app is a shared core with one backend per system.

```
ymirror/                  one repository, a package per folder
  bridge/                 the Pi program, with the listener for senders
  docs/                   the protocols, this plan, the desktop brief
  android/                the Kotlin app (§3a)
  desktop/
    core                  connection, discovery, keyframe requests, bitrate, settings
    backend               trait: start(display, settings) -> encoded pictures;
                                 request_keyframe(); set_bitrate()
    ui                    tray icon or small window: display, Pi, bitrate, start/stop, status
```

Three ways to fill in the backend:

| Backend | Effort | Latency and control | Notes |
|---|---|---|---|
| ffmpeg as a subprocess | days | fair; no keyframes on demand | every OS and every hardware encoder through flags; ffmpeg must be shipped |
| GStreamer (`gstreamer-rs`) | 1–2 weeks | good; keyframes on demand | one pipeline description per OS; large runtime to ship |
| native APIs | 1–2 weeks per OS | best; frames stay on the GPU | see below |

Recommendation: ffmpeg first, native second.

1. The ffmpeg backend proves the link, the Pi side and the encoder settings found
   in experiment A, on every system, with little code.
2. Then the native backends, Windows and macOS:
   - **Windows:** Windows Graphics Capture, then Media Foundation's hardware
     encoders. One API covers Nvidia, AMD and Intel, discrete or integrated,
     which is the point given the mix of machines. It exposes fewer knobs than
     the vendors' own SDKs, so experiment A's results decide whether it is
     enough or NVENC/AMF/QSV need calling directly.
   - **macOS:** ScreenCaptureKit, then VideoToolbox. One API for Apple Silicon
     and Intel Macs.
3. Linux keeps the ffmpeg backend unless it turns out to matter.

Each backend picks the encoder at start: hardware if it passed, x264 otherwise.

## 3a. The Android app (Kotlin)

Capture is MediaProjection, encoding is MediaCodec, in both modes. Only where the
pictures go differs.

- **To the Pi:** the protocol of §2 over a socket. Small: no H.264 handling.
- **Direct to the goggles:** everything `bridge/src/output` does, in Kotlin, over the
  USB accessory API: DUML and LogicLink framing, video packets, pings, and the
  start command repeated until the goggles are in the simulator.
  `GOGGLES_PROTOCOL.md` is the spec for this and was written for it. Still
  unverified there: the AOA handshake as seen from a real phone (§2 of that
  guide).

For the direct mode the stream must fit the goggles without the Pi's help. If
experiment B succeeds, that is encoder settings. If not, it is a Kotlin port of
the rewriter; the Rust tests' inputs and expected outputs become its test
vectors.

## 4. Order of work

1. Experiment A: which hardware encoders pass the dry-run check.
2. Experiment B: do the goggles accept other parameter sets.
3. If needed after 1 and 2: let the rewriter accept `pic_order_cnt_type = 0`.
4. The link spec and the native listener on the Pi, tested with a sender that
   replays a file.
5. Keyframe requests and status from the Pi.
6. Desktop core with the ffmpeg backend, command line only.
7. Wi-Fi behaviour of §2.1, measured on a real network.
8. mDNS discovery, then the tray UI.
9. Native backends: Windows, then macOS (or the other way round, by which is
   used more).

Android can run alongside from step 4 on, as it shares only the specs. Its
direct mode depends on nothing but step 2, so it can start right after that.

Steps 1–2 decide how hard the native backends and Android's direct mode are, so
they come first.

## 5. Hardware at hand, and what goes first

| Machine | Tests |
|---|---|
| Windows PC, i5-11400, RTX 4070 | `h264_nvenc`; `h264_qsv` on the i5's UHD 730, if the integrated GPU is enabled in the BIOS alongside the RTX |
| MacBook Air M3 | `h264_videotoolbox` |
| Pixel 6 | MediaCodec, and the AOA handshake for the direct mode |

No AMD hardware, so AMF stays untested; those machines get the x264 fallback
until someone can test one.

Desktop first, on the Windows PC with the ffmpeg backend. It is what replaces
OBS, it has two of the three encoders to test, and it forces the Pi's listener
and keyframe requests into existence, which Android's network mode then reuses.
After that: Android to the Pi, then Android direct, which is the hardest piece
(the unverified handshake, and a stream that must fit the goggles with no Pi to
fix it).
