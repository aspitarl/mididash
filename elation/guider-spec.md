# Guider node (fork-only, Elation Station)

Status: G1 (scale snap) and G3 (mono) built 2026-12-01 on branch `feature/guider`. Replaces the "DMK Guider" rack in the Ableton sets, once, before Ableton.

## What the rack does today (read from the five .als sets)
- Scale: Ableton Scale device following the set's scale; out-of-scale notes move down a semitone. On in every set.
- Mono ("MIDI monopoly fixed"): on for the DMK in three sets.
- Quantize, MIDI_Wrap, ai.notes-gate: off in every set.

## Stages
- **G1 scale snap** (this branch): done, see below.
- **G2 Scale Out**: a Max for Live device that sends the set's root and scale as the scale message below, through a Windows MIDI Services loopback port (built into Windows; no loopMIDI needed). Not built.
- **G3 mono**: done. Checkbox in the inspector, off by default. One note per channel, last key wins. Releasing the newest key brings back the most recent key still held (Lee, 2026-12-01), snapped to the current scale, at its original velocity. Releasing an older key is silent. Poly aftertouch only from the newest key. Switching mono on or off sends note-offs for everything sounding and forgets held keys.
- **G4 quantize with Ableton Link**: deferred; not used in the sets.

## G1 behavior
- Ports: input `*` (notes; everything else passes through unchanged), input `Scale` (scale messages only), output `*`.
- Snap modes: down (default, matches the sets), up, nearest (ties go down). Notes that would leave 0-127 go the other way.
- Default scale: C natural minor. Scale "Off" (no intervals) passes every note through.
- Note-off releases the note its note-on was mapped to, even if the scale changed while the key was held.
- Two keys mapped to the same note on the same channel: one note-on, and the note-off is sent when the last of them is released.
- Note-on with velocity 0 counts as a note-off. Poly aftertouch follows the key's mapped note. Note-offs for keys the guider never saw are dropped.
- Channels are independent.
- Settings (root, scale, snap) are saved with the project. The inspector refreshes once a second, so scale changes from the Scale input show up.

## Scale message (Scale input)
Control change on MIDI channel 16 (status 0xBF):

| CC | Value |
|---|---|
| 118 | root pitch class, 0 = C ... 11 = B |
| 119 | intervals 0-5 above the root, bit i = interval i |
| 120 | intervals 6-11 above the root, bit i = interval i + 6; applies root and intervals |

Send 118, 119, then 120. Nothing changes until 120 arrives. Example, D major (intervals 0 2 4 5 7 9 11): CC118=2, CC119=0b110101=53, CC120=0b101010=42.

## Tests
`src-tauri/src/devices/guider.rs` has 17 unit tests. The Tauri test binary does not start on Windows (STATUS_ENTRYPOINT_NOT_FOUND, affects all mididash tests, not the guider), so run them on Linux, or in a scratch crate holding only `device.rs` and `guider.rs`.
