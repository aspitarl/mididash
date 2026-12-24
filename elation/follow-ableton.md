# Follow the Ableton set

mididash keeps one project file per Ableton set and switches with Live. Built 2026-12-02 for Lee's rig (decided with Lee: save before switching, files in elation-station `mididash_settings/`). Changed 2026-12-13: a set without a file no longer creates one from default.json.

## How it works
- A watcher reads Live's window title once a second (EnumWindows, Windows only; `tasklist /v` took 10-30 s and was dropped 2026-12-15), using the same parsing as harmkit's preset follower: `<set>[*] - Ableton Live 12 Suite`. Turning Follow off and on re-checks at once.
- The project files live in **the folder of the current project file**. For the rig that is `elation-station\mididash_settings\`. Open `default.json` (or any set file) there once; from then on mididash follows.
- When the set changes, mididash:
  1. saves the current project to its file;
  2. sends All Notes Off and All Sound Off (CC 123 and 120) on every channel of every output;
  3. opens `<set name>.json` from the same folder (characters not allowed in file names become `_`).
- A set with no file yet: nothing changes. The current project stays open and a message says there's no project for that set (Lee, 2026-12-13: same rule as harmkit; the Elation Station preset convention is in elation-station `notes/docs/preset-following-spec.md`). Use Save As in the projects folder to make one.
- Live's unsaved "Untitled" set is ignored.

## Seeing what it does
- The banner at the top left of the graph shows the Ableton set, the open project, and **Follow ON/OFF** (click to toggle; remembered). It shows "Switching..." during a switch.
- The window title shows the same: `Mididash - <project> - Ableton: <set>`.
- A message appears after each switch: "Switched to ... (saved ...)", or "New set ...: created ...".
- Turn Follow OFF while editing a project you do not want switched out from under you.

## Editing several set files at once
The files are plain JSON in git. Close mididash first: the running app saves its own copy when the set changes and would overwrite edits made underneath it.
