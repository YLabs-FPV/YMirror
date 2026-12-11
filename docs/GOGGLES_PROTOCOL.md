# Sending live video to DJI Goggles Integra over USB — implementer's guide

Everything needed to write a sender from scratch (e.g. a Kotlin Android app). The
reference implementation is `live_stream.py`; `PROTOCOL.md` has the research history.
Every rule here is confirmed on hardware unless marked **(unverified)**.

Byte order is little-endian everywhere. Offsets are 0-based.

---

## 1. The big picture

The goggles have a mode where a phone running DJI's simulator app sends them video
over USB. We pretend to be that phone.

```
video source ──H.264──> sender ──USB bulk──> goggles
                          │  ▲
                          └──┘ control messages both ways on the same pipe
```

There is a second way in, without AOA: the goggles' USB port as a device that a
computer drives, the way DJI Assistant does. Same messages, different framing and
limits; see §8. Everything else in this guide is the AOA path.

A session is:

1. Open the USB pipe.
2. Send the start messages (§5).
3. Send one **video packet** per H.264 frame (§4), and a **ping** every 0.5 s (§5).
4. To stop: finish the packet you are writing, then just stop sending.

## 2. USB transport

- The goggles are the USB **host**. The sender is a USB **device** in Android Open
  Accessory mode: VID `0x18D1`, PID `0x2D00`, one vendor-specific interface with one
  bulk IN and one bulk OUT endpoint.
- It is a plain byte stream in each direction. Message boundaries are **not** tied to
  USB transfers: write the bytes in any chunk sizes, and reassemble what you read.
- On the Pi this is a `gser` gadget (`/dev/ttyGS0`, raw mode). On Android it is the
  **USB accessory API**: `UsbManager.getAccessoryList()` → `requestPermission()` →
  `openAccessory()` → a `ParcelFileDescriptor` you read and write as streams.
- **(unverified on Android)** The Pi shows up already in accessory mode, so we never
  saw the AOA handshake. A real phone gets identification strings (manufacturer,
  model, version) from the goggles first. Your app can open the accessory without
  knowing them; log `UsbAccessory.getManufacturer()/getModel()/getVersion()` to learn
  them if you want an `accessory_filter` for auto-launch.

## 3. Framing

There are two frame types on the pipe.

### 3.1 DUML frame (control messages)

```
0      0x55
1      length, low 8 bits            length = 13 + body size (whole frame)
2      0x04 | (length >> 8)          (version 1 in the top 6 bits)
3      CRC-8 of bytes 0..2
4      source                        we are 0x02
5      destination
6..7   sequence number (LE16)
8      type                          0x40 = request, 0xC0 = acknowledgement
9      command set
10     command id
11..   body
last 2 CRC-16 of everything before it (LE16)
```

### 3.2 LogicLink frame (wrapper)

```
0..1   0x55 0xCC
2..3   port (LE16)
4..5   payload length (LE16)
6..7   0x00 0x00
8..    payload
```

| Port | Direction | Payload |
|------|-----------|---------|
| `0x5749` | sender → goggles | one DUML frame (control) |
| `0x574A` | sender → goggles | one video packet (§4) |
| `0x7530` | goggles → sender | one DUML frame |

Send every control message wrapped on `0x5749`. Everything the goggles send arrives
wrapped on `0x7530`. To parse incoming data: find `55 CC`, read the length, take the
payload.

### 3.3 Checksums

```kotlin
fun crc8(data: ByteArray, len: Int = data.size): Int {       // init 0x77, poly 0x8C reflected
    var c = 0x77
    for (i in 0 until len) {
        c = c xor (data[i].toInt() and 0xFF)
        repeat(8) { c = if (c and 1 != 0) (c ushr 1) xor 0x8C else c ushr 1 }
    }
    return c and 0xFF
}

fun crc16(data: ByteArray, len: Int = data.size): Int {      // init 0x3692, poly 0x8408 reflected
    var c = 0x3692
    for (i in 0 until len) {
        c = c xor (data[i].toInt() and 0xFF)
        repeat(8) { c = if (c and 1 != 0) (c ushr 1) xor 0x8408 else c ushr 1 }
    }
    return c and 0xFFFF
}
```

Check values: `crc8(55 13 04) = 0x03`, `crc16("123456789") = 0x7109`.
Use a 256-entry table for `crc16` in production — it runs over every video byte.

## 4. Video packet

One LogicLink frame on port `0x574A` whose payload is:

```
59-byte header  +  H.264 bytes  +  CRC-16 (LE16) of header and H.264 bytes
```

Header (all bytes not listed are `0x00`):

| Offset | Value | Meaning |
|-------:|-------|---------|
| 0..2   | `55 18 08` | fixed |
| 3..4   | LE16 | `59 + n + 2`, where n = H.264 bytes in this packet |
| 5..6   | `60 00` | fixed |
| 7..8   | LE16 | packet counter, low 16 bits |
| 13     | `02` | fixed |
| 15, 16, 18 | `01` | fixed |
| 19     | `1C` | fixed |
| 22     | `09` | fixed |
| 23     | CRC-8 | `crc8` of header bytes 0..22 — compute it last |
| 24..25 | `0B 53` | fixed |
| 28     | 0/1 | 1 if this frame is split over several packets |
| 29     | 0/1 | 1 on the last packet of a frame |
| 31..34 | LE32 | packet counter (starts at 0, +1 per packet) |
| 35..38 | LE32 | timestamp in milliseconds |
| 39..42 | `FF FF FF FF` | fixed |
| 43     | `20` | fixed |
| 47..50 | LE32 | n = H.264 bytes in this packet |
| 51     | 0/1 | 1 on the first packet of a frame |

Rules:

- **One frame per packet** when it fits. A packet carries at most **65404** H.264
  bytes; a bigger frame is cut into consecutive packets (flag 28 = 1 on all of them,
  51 = 1 on the first, 29 = 1 on the last). A normal frame has 28 = 0, 29 = 1, 51 = 1.
- **Timestamp**: a millisecond clock that advances in real time; all packets of a
  frame share it. Start it at a large value — small bases (e.g. 100000) stall after a
  second or two. The reference uses `(unix_ms & 0xFFFFFFFF) | 0x40000000` plus the
  milliseconds elapsed since the session started, stamped when the frame is sent.
- The goggles validate both checksums; a wrong one means a black screen.

Test vector — H.264 bytes `00 00 00 01 09 F0`, packet counter 7, timestamp
`0x6B2F1234`, single-packet frame. The full LogicLink frame (lines: LogicLink header, 59-byte
video header in two lines, H.264 bytes, CRC-16) is:

```
55cc4a5743000000
551808430060000700000000000200010100011c000009b20b5300000001000700000034122f6b
ffffffff20000000060000000100000000000000
0000000109f0
240f
```

## 5. Control messages

One 16-bit sequence counter for everything you send, +1 per message (the reference
starts at `0x0200`). Source is always `0x02`, type `0x40`. Send each wrapped on port
`0x5749`.

| When | Dest | Cmd set/id | Body | Needed? |
|------|------|-----------|------|---------|
| start | `0x1C` | `0B / 1A` | `01 01 00 00` | **Yes — no picture without it.** Ack body `00` = accepted. |
| start, then every 0.5 s | `0x1C` | `00 / 00` | `00 00 20 00 00 00` | **Yes — see below.** Acked every time. |
| start | `0x3C` | `00 / FF` | `00` | Optional. The ack carries the firmware version string. |
| start | `0xBC` | `00 / 4F` | `04 00 00 00 00 FF FF FF FF` | Optional. |

The reference sends, in order: ping, `00/FF`, `00/4F`, `0B/1A`, then video, with a
ping every 0.5 s. Exact bytes for those first four (seq `0x0200`..`0x0203`):

```
55cc49571300000055130403021c00024000000000200000003372
55cc49570e000000550e0466023c01024000ff00efc6
55cc495716000000551604fc02bc020240004f0400000000ffffffff2b35
55cc49571100000055110492021c0302400b1a010100002e07
```

**The ping is how the goggles know you are still there.** A session works without
it, but then the goggles never notice the sender left and stay stuck in simulator
mode until they are rebooted (unplugging does not help). With pings, they leave by
themselves once the pings stop.

**Destination `0x1C` only exists in simulator mode.** In the goggles' menu it
answers nothing: no ping acks and no ack for `0B/1A`, which is simply lost (`0x3C`
and `0xBC` answer in either mode). The moment the goggles enter simulator mode the
ping acks begin. So a sender started early must repeat `0B/1A` until it is acked
with `00`, and send a keyframe first after that.

There is no known stop command. `0B/1A` with a zeroed body is rejected (ack body
`D6`).

### What the goggles send back

All on port `0x7530`. You must keep reading so their side never blocks, but you can
ignore the content. Useful ones:

- Acks: type `0xC0`, same sequence number, command and source = the destination you
  addressed. Counting ping acks is a good "link alive" indicator.
- Their own status traffic (type `0x00`/`0x40`, from `0x0E`, `0x59`, `0xBC`, …) can
  be ignored; nothing needs answering.

## 6. What the H.264 must look like

The goggles' decoder is strict. The stream must be:

- 1920×1080, 60 fps (30 fps works too **(unverified)**), progressive, 4:2:0 8-bit
- High profile, CABAC, 8×8 transform enabled
- **Exactly 1 reference frame**, no B-frames (the first frame shows and then the
  picture freezes if there are more references)
- One slice per frame, no weighted prediction
- Annex-B with **4-byte start codes** (`00 00 00 01`)
- Only these NAL units: SPS, PPS, IDR slice, P slice. Strip SEI, AUD and filler.
- SPS + PPS directly in front of every keyframe (IDR), in the same packet
- The first frame of a session must be a keyframe
- Bitrate 1.5–9 Mbps is known to work

The parameter sets the goggles are known to accept (what DJI's app sends):

```
SPS  67 64 00 2a ac b4 03 c0 11 3f 2c d4 08 08 08 1e 28 55 40
PPS  68 ee 0d 8b
```

Decoded: `log2_max_frame_num = 4` (frame_num wraps at 16), `pic_order_cnt_type = 2`,
`num_ref_frames = 1`, 120×68 macroblocks; PPS `pic_init_qp = 29`, no deblocking
control, no weighted prediction, 8×8 transform on, chroma QP offsets 0.

DJI's slices: IDR has `nal_ref_idc = 3` (NAL byte `0x65`), P has `nal_ref_idc = 1`
(`0x21`), `slice_type` 2 (I) / 0 (P), `idr_pic_id` cycling 1, 2, 0, 1, …

### 6.1 Two ways to get there

**A. Encode to match, send DJI's SPS/PPS, fix up slice headers** — what the Pi does,
confirmed working with x264. Each slice header is re-written so it parses under
DJI's SPS/PPS; the compressed picture data after the header is copied untouched.
Per slice:

1. Remove emulation-prevention bytes (`00 00 03` → `00 00`) from the NAL payload.
2. Parse the header with the **source** SPS/PPS: `first_mb`, `slice_type`, `pps_id`,
   `frame_num` (source bit width), `idr_pic_id` (IDR only), for P slices the
   `num_ref_idx_override` flag (+ value) and ref-list modification, the weighted
   prediction table if the source PPS has it (discard), the reference marking bits,
   `cabac_init_idc` (P only), `slice_qp_delta`, and the deblocking fields if the
   source PPS has them (discard). The header ends at the next byte boundary (CABAC
   alignment); everything after is picture data.
3. Write a new header: `first_mb`, `slice_type % 5`, `pps_id`, `frame_num` modulo 16
   in 4 bits, `idr_pic_id` from the 1,2,0 cycle, the P-slice fields as parsed, the
   marking bits as parsed, `cabac_init_idc`, then
   `slice_qp_delta + (source pic_init_qp − 29)`, then pad with 1-bits to a byte
   boundary.
4. Set the NAL byte to `0x65` / `0x21`, append the picture data, re-insert
   emulation prevention, prefix `00 00 00 01`.

The encoder must use zero deblocking offsets, since those fields are dropped. See
`rewrite_slice()` in `make_tx_bin.py` (about 80 lines) for the exact field order.
x264 settings that satisfy all of this:

```
bframes=0 ref=1 slices=1 sliced-threads=0 weightp=0 psy=0 chroma-qp-offset=0
aud=0 repeat-headers=1 scenecut=0 deblock=0:0 cabac=1 8x8dct=1
```

**B. Send your encoder's own SPS/PPS unchanged** — confirmed on hardware for four
encoders: x264 with the settings above, NVENC (RTX 4070), whose SPS declares 2
reference frames, carries VUI and differs from DJI's in most fields,
VideoToolbox (M3, `pic_order_cnt_type = 0`) and MediaCodec (Pixel 6). Only SEI
and the other extra NAL units were stripped; SPS, PPS and slices went out
untouched. So the goggles do not need DJI's exact
parameter sets. Which of the rules at the top of this section still hold in this
mode is not known: all four streams were High profile, CABAC, one slice per picture,
no B-frames, and predicted only from the previous picture. Stay within that.

For Android `MediaCodec`: request AVC High profile, 1920×1080, 60 fps, CBR, no
B-frames (`KEY_MAX_B_FRAMES = 0`), a long I-frame interval (5–10 s is fine — the USB
link loses nothing), and low-latency mode where available. Then check the SPS/PPS it
actually produces against the list above; hardware encoders differ, and the number
of reference frames is the one that bit us.

## 7. Sender loop

```
open pipe
seq = 0x0200; packet = 0
send ping, 00/FF, 00/4F, 0B/1A                    (each: DUML → wrap on 0x5749)
t0 = now; base = (unix_ms & 0xFFFFFFFF) | 0x40000000

in parallel:
  reader:  read pipe, split LogicLink frames, (optionally) log acks
  pinger:  every 0.5 s send a ping
  video:   wait for the first keyframe, then for each encoded frame:
             fix it up (§6), split into ≤65404-byte pieces,
             ts = base + ms since t0,
             send one video packet per piece

on stop: finish the current packet, stop sending, close.
```

All writes go to one pipe, so serialise them (one writer thread or a lock) — a ping
must never land in the middle of a video packet.

Practical notes from the Pi version:

- Send frames as they are produced; never queue. If you fall behind, skip ahead to
  the newest keyframe instead of playing a backlog.
- Do not pace or pad frames; the goggles show each frame when it arrives.
- Encoder latency dominates: use the encoder's low-latency mode and avoid frame
  reordering/lookahead.
- A new stream can start mid-session (new keyframe, same counters and clock).

## 8. The PC interface: goggles as a USB device

What the desktop sender (`desktop/src/goggles/`) uses. Here the **computer is the
host** and the goggles are the device, so no AOA and no phone.

### 8.1 Transport

- Plug the goggles into a USB-A port with an A-to-C cable. They show up as
  `2CA3:0020`. Video goes to **interface 4** (class `FF/43/01`), bulk OUT `0x04`,
  bulk IN `0x85`, 512-byte packets. It needs a high-speed link; at full speed
  (12 Mbps) video can't keep up.
- On Windows the interface is only reachable through the libusb-win32 driver DJI
  Assistant 2 installs (`libusb0.dll`). macOS and Linux open it directly.
- Keep several reads queued on IN all the time, so a read is never cancelled
  mid-transfer.

### 8.2 Framing

Plain **DUML V1** frames (§3.1) back to back, with **no LogicLink wrapper** in either
direction. A frame is at most **1023 bytes** (the 10-bit length).

Addresses are one byte: `type | index << 5`.

| Who | Type/index | Byte |
|-----|-----------|------|
| us (PC) | 10/1 | `0x2A` |
| goggles | 28/0 | `0x1C` |
| goggles' system | 28/1 | `0x3C` |

Replies are routed by sender, and only replies to `0x2A` come back over this USB
interface, so the source byte must be `0x2A`, not the `0x02` used on the AOA path.

### 8.3 Session

The same messages as §5, in this order:

1. Ping (`00/00`, body `00 00 20 00 00 00`) to `0x1C` every 0.5 s, needing an ack.
   No ack within 4 s of opening, or 1.5 s of silence after that, means the link is
   gone.
2. Once a ping is acked: identity `00/FF` (body `00`) to `0x3C`. Ack body = `00` +
   the identity string: `E3T ZV900…` is Goggles 2, `E3T ZV901…` Goggles Integra.
3. Then simulator mode `0B/1A` (body `01 01 00 00`) to `0x1C`, once a second until
   it's acked with `00`. It's only accepted on the goggles' **More → DJI Virtual
   Flight** screen; outside it there's no answer at all.

Requests are type `0x40` (ack after execution). Stopping is the same as §5: stop
pinging and the goggles leave simulator mode.

### 8.4 Video

Each picture goes as one or more DUML requests `0B/53` to `0x3C`, type `0x00`
(no ack), sharing the sequence counter with the control messages. Body:

```
32-byte fragment header  +  up to 978 H.264 bytes
```

| Offset | Value | Meaning |
|-------:|-------|---------|
| 1      | 0/1 | 1 if the picture is split over several packets |
| 2      | 0/1 | 1 on the last packet of a picture |
| 4..7   | LE32 | fragment counter (+1 per packet, across pictures) |
| 8..15  | LE64 | timestamp: low 32 bits of Unix ms, **sign-extended** |
| 16..19 | LE32 | `32`, the header length |
| 20..23 | LE32 | n = H.264 bytes in this packet |
| 24     | 0/1 | 1 on the first packet of a picture |

All other bytes are `0x00`. 978 = 1023 − 13 (DUML) − 32 (header), so a 50 KB
picture is about 52 packets.

This is the same body the AOA video packet carries (§4 bytes 27..58: offsets 28,
29 and 51 are the flags here, and its `FF FF FF FF` is the sign extension). AOA
wraps it in one DUML V2 frame of up to 65404 bytes; here it's chopped into
V1 frames.

### 8.5 What's different from AOA

- **Picture size limit.** Pictures up to ~49 KB show; ~65 KB ones freeze the
  goggles until they're power-cycled. The sender drops anything over 56 KB and
  keeps the average at 50 KB (24 Mbps at 60 fps). The AOA path has no such limit.
- **Keyframes.** A keyframe small enough for that limit looks visibly worse than
  the P pictures around it (~54 → ~33 dB PSNR), a pulse every keyframe. So the
  encoders use **intra refresh** (x264 `intra-refresh=1`, NVENC
  `-intra-refresh 1 -single-slice-intra-refresh 1`): one IDR, then a moving
  column of intra blocks.
- **Starting the picture.** A keyframe sent within ~1 s of simulator mode starting
  isn't shown, and neither is the first one after that. The second keyframe,
  ~0.5 s later, starts the picture. The sender waits 1 s, sends a keyframe, then
  ~30 pictures later sends that same keyframe again in place of a picture. With
  intra refresh there's no new keyframe to wait for, so a lost picture is also
  replaced by that stored keyframe.
- Same stream rules as §6: SEI, AUD and filler are stripped before sending.

## 9. Known gaps

- The AOA identification strings and the Android side in general (§2).
- Which stream rules still apply when the encoder's own SPS/PPS are sent (§6.1 B).
- Why the keyframe right after simulator mode starts isn't shown on the PC path
  (§8.5).
- Windows: the goggles occasionally drop off USB and re-enumerate mid-session
  ("A device attached to the system is not functioning"); cause unknown.
- A proper "leave simulator mode" command (§5); today the exit is "stop pinging".
- Audio: none seen in this path.
