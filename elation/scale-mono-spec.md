# Scale and Mono nodes, and node bypass (fork-only, Elation Station)

Status 2026-12-01: built on branch `feature/guider`. They replace the "DMK Guider" rack in the Ableton sets, once, before Ableton. The earlier combined "Guider" node was dropped (clean break: projects saved with a Guider node will not load it).

## What the rack does today (read from the five .als sets)
- Scale: Ableton Scale device following the set's scale; out-of-scale notes move down a semitone. On in every set.
- Mono ("MIDI monopoly fixed"): on for the DMK in three sets.
- Quantize, MIDI_Wrap, ai.notes-gate: off in every set.

Rack order is mono, then scale. Wire Mono before Scale to match.

## Scale node
- Ports: input `*` (notes; everything else passes through unchanged), input `Scale` (scale messages only), output `*`.
- Snap modes: down (default, matches the sets), up, nearest (ties go down). Notes that would leave 0-127 go the other way.
- Default scale: C natural minor. Scale "Off" (no intervals) passes every note through.
- Note-off releases the note its note-on was mapped to, even if the scale changed while the key was held.
- Two keys mapped to the same note on the same channel: one note-on; the note-off is sent when the last of them is released.
- Note-on with velocity 0 counts as a note-off. Poly aftertouch follows the key's mapped note. Note-offs for keys it never saw are dropped. Channels are independent.
- Settings (root, scale, snap) are saved with the project. The inspector refreshes once a second, so changes from the Scale input show up.

## Mono node
- One note per channel, last key wins.
- Releasing the newest key brings back the most recent key still held, at its original velocity (Lee, 2026-12-01). Releasing an older key is silent.
- Poly aftertouch only from the newest key. Everything else passes through.

## Bypass (all nodes except inputs, outputs, virtual cables and notes)
- Toggle: the dot in a node's header (for plain nodes), or the Bypass checkbox in the inspector (all bypassable nodes). Bypassed nodes are dimmed. Saved with the project.
- The hub passes messages arriving on a bypassed node's `*` input straight to its `*` output. Messages to other inputs are dropped.
- Scale and Mono handle bypass themselves so nothing sticks: on any bypass change they send note-offs for everything sounding and forget held keys; while bypassed they pass notes through but keep track of them. Scale keeps listening to scale messages while bypassed.
- Generic; could go upstream as its own pull request.

## Scale message (Scale input)
Control change on any channel (Live rewrites the channel to the track's MIDI To channel). CCs 102-104 have no defined use in MIDI; the first version used 118-120, but 120 is All Sound Off, so it was moved (2026-12-01).

| CC | Value |
|---|---|
| 102 | root pitch class, 0 = C ... 11 = B |
| 103 | intervals 0-5 above the root, bit i = interval i |
| 104 | intervals 6-11 above the root, bit i = interval i + 6; applies root and intervals |

Send 102, 103, then 104. Nothing changes until 104 arrives. Example, D major (intervals 0 2 4 5 7 9 11): CC102=2, CC103=0b110101=53, CC104=0b101010=42.

Sender: the Scale Out Max for Live device, kept in elation-station `m4l-devices/` (`Scale Out.amxd` and `scaleout.js`), a MIDI Effect ([live.thisdevice] -> [js scaleout.js] -> [midiout]), using Live 12's `live_set` properties `root_note` and `scale_intervals` (both observable; Cycling '74 LOM docs, checked 2026-12-01). Route it through a Windows MIDI Services loopback port (built into Windows; no loopMIDI needed).

## Later
- Quantize with Ableton Link: deferred; not used in the sets.

## Tests
`scale.rs` (13) and `mono.rs` (6) unit tests. The Tauri test binary does not start on Windows (STATUS_ENTRYPOINT_NOT_FOUND, affects all mididash tests), so run them on Linux, or in a scratch crate holding only `device.rs`, `scale.rs` and `mono.rs`. The hub bypass path has no automated test.
