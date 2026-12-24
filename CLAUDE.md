# mididash, Elation Station fork

Public fork of tiagolr/mididash (Rust + Vue, Tauri) used on Lee's live rig. Work on branch `elation`. What the fork
adds: `elation/README.md`. Rig notes, presets and the journal are in the private `elation-station` repo, normally
beside this one; do not copy private notes here.

- Build: `elation\build-windows.bat` (add `install` after a fresh clone). Close mididash first.
- Test: `elation\test-windows.bat`.
- Project files are in `elation-station\mididash_settings\`. A new node type must still load old files.
- For a pull request upstream, branch from `upstream/master` and leave out `elation/` and this file.
