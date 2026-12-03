# Elation Station fork of mididash

Fork of tiagolr/mididash for Lee's Elation Station rig. Branch `elation` is what runs on the rig; feature branches merge into it.

Fork-only additions (on top of upstream master):
- Click a connection to select it, Delete removes it; double-click removes it (upstream issue #1; draft PR open).
- Build fix: `stylus` and `sass` declared as dev dependencies.
- Scale and Mono nodes, and bypass for every processing node: `scale-mono-spec.md`.
- Hub fix: messages from inputs reach named input ports (the Scale node's Scale input).
- Follow the Ableton set: one project file per set. See `follow-ableton.md`.

Scale Out (the Max for Live device that sends Live's scale): elation-station `m4l-devices/`.

## Build on Windows
```
git clone -b elation https://github.com/aspitarl/mididash.git
cd mididash
elation\build-windows.bat install
```
Later builds: `elation\build-windows.bat`. Close mididash first. Output: `src-tauri\target\release\mididash.exe`.

The fork uses the same app settings as an installed mididash, so it opens the last project. Back up your project file before saving it with the fork: upstream mididash skips node types it does not know (Scale, Mono).

## Tests
The Tauri test binary does not start on Windows (STATUS_ENTRYPOINT_NOT_FOUND). Run `cargo test` on Linux, or copy `hub.rs` and `devices/{device,scale,mono}.rs` into a scratch crate with stub `app::emit` and `globals::EVT_MIDI`.
