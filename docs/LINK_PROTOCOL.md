# The link between a sender and ymirror — protocol, version 1

How a sender app (desktop or Android) delivers video to ymirror on the Pi. The
Pi's side is `bridge/src/input/net.rs` and `bridge/src/input/wire.rs`. mDNS is
not implemented yet.

All integers are little-endian.

## 1. Transport

- TCP, the Pi listens on port **9735**. The sender connects.
- Both sides set `TCP_NODELAY`.
- One sender at a time: a new connection replaces the one before it.
- The Pi announces itself over mDNS as `_ymirror._tcp` (planned, not required
  for a first version: an address typed by the user is enough).

## 2. Messages

Every message, in either direction:

```
0      type
1..4   length of the body (LE32)
5..    body
```

A body longer than 4 MiB is an error: close the connection. A message of an
unknown type is skipped using its length, so later versions can add types.

### Sender → Pi

| Type | Name | Body |
|---|---|---|
| `0x01` | Hello | `59 4D 49 52` ("YMIR"), version LE16 = 1, width LE16, height LE16, frames per second LE16, then the sender's name as UTF-8 to the end of the body (may be empty) |
| `0x02` | Picture | flags (bit 0 = keyframe, others 0), timestamp LE32, then the picture |
| `0x03` | Alive | empty |

### Pi → sender

| Type | Name | Body |
|---|---|---|
| `0x81` | Welcome | version LE16 = 1 |
| `0x82` | Status | state, pictures shown LE32, pictures skipped LE32 |
| `0x83` | NeedKeyframe | empty |
| `0x84` | Notice | level (0 = info, 1 = warning, 2 = fatal), then UTF-8 text |

## 3. Rules

**Start.** The sender's first message is Hello. The Pi answers Welcome, or a
fatal Notice and closes (wrong magic or a version it doesn't speak). The sender
may send pictures without waiting for the Welcome.

**Picture.** One whole picture (access unit) per message, as the encoder made
it:

- H.264 Annex B, every NAL unit behind a start code (`00 00 01` or
  `00 00 00 01`).
- A keyframe is an IDR picture and carries its SPS and PPS in front of the IDR
  slice, in the same message. Bit 0 of the flags is set on these and only these.
- Other NAL units (SEI, access unit delimiters, filler) may be present; the Pi
  drops them.
- The first picture of a connection must be a keyframe. The Pi drops pictures
  until one arrives.
- The timestamp is milliseconds on any clock of the sender's that only goes
  forward, taken when the picture was captured. It wraps. The Pi uses it for
  logs only.

The sender does not adapt the stream to the goggles; the Pi does that. But the
encoder has to be set up so that the Pi can (see the sender's own brief, or
`GOGGLES_PROTOCOL.md` §6). When it isn't, the Pi says why in a Notice.

**NeedKeyframe.** The sender makes the next picture it encodes a keyframe. The
Pi sends this when the goggles start showing video, and after it has had to drop
pictures. A sender whose encoder can't do this ignores the message, and must
then produce a keyframe at least once a second by itself.

**Status.** Sent by the Pi once a second, and at once when the state changes.

| State | Meaning |
|---|---|
| 0 | nothing heard from the goggles (not plugged in, or off) |
| 1 | goggles there, but not in their simulator: nothing is shown |
| 2 | goggles are showing the video |

"Shown" and "skipped" count pictures since the connection began: sent on to the
goggles, and dropped by the Pi because they arrived late or couldn't be used.

**Notice.** Text for the user or the log. After a fatal one the Pi closes the
connection. A warning or fatal Notice about the stream (for example "3 reference
frames, the goggles keep 1") means the encoder settings need changing.

**Staying alive.** A sender with nothing to send for a second sends Alive.
Either side that has received nothing for 5 seconds closes the connection.
The sender then reconnects, and starts over with Hello and a keyframe.

**Ending.** Either side just closes the connection.

## 4. Test vectors

Hello: version 1, 1920×1080, 60 fps, name "pc"

```
01 0e000000  594d4952 0100 8007 3804 3c00 7063
```

Picture: keyframe, timestamp `0x01020304`, picture bytes `00 00 00 01 09 f0`

```
02 0b000000  01 04030201 0000000109f0
```

Alive

```
03 00000000
```

Welcome

```
81 02000000  0100
```

Status: showing, 1000 shown, 3 skipped

```
82 09000000  02 e8030000 03000000
```

NeedKeyframe

```
83 00000000
```

Notice: fatal, text "no"

```
84 03000000  02 6e6f
```
