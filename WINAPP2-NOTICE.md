# Winapp2 notice

`src-tauri/winapp2.json` is an adaptation of **Winapp2.ini**, a community database of cleaning routines.

- **Original work:** [Winapp2](https://github.com/MoscaDotTo/Winapp2) by the Winapp2 project and its contributors (version 261121 at the time of the last import).
- **License of the original and of `src-tauri/winapp2.json`:** [Creative Commons Attribution-ShareAlike 4.0 International (CC BY-SA 4.0)](https://creativecommons.org/licenses/by-sa/4.0/).
- **The rest of Kleaner** (source code, `cleaners.json`, `knowledge.json`, documentation) is under the [MIT license](LICENSE). Only `winapp2.json` carries the ShareAlike terms.

## What was changed

Kleaner did not copy Winapp2.ini as is. `src-tauri/src/winapp2.rs` converts and filters it, and the result is committed as `winapp2.json`:

- Only file entries (`FileKey`) are kept. Registry entries (`RegKey`) are dropped: Kleaner does not clean the registry.
- Only folders that are clearly disposable are kept: caches, temporary files, logs, crash dumps and thumbnails, in AppData, LocalLow, hidden profile folders and ProgramData.
- Everything that could touch your data or your sessions is dropped: cookies, history, passwords, bookmarks, autofill, local storage, sessions, saves, downloads, documents, backups, security software, and the cache of Google Drive and Dropbox.
- Entries that Winapp2 itself does not tick by default or that carry a warning are dropped.
- Exclusions (`ExcludeKey`) are kept: the excluded files are never deleted, sub-folders included. An entry with an exclusion Kleaner cannot apply is dropped.
- When a folder is not disposable as a whole, only its disposable patterns are kept (`*.log`, `*.tmp`, `*.dmp`, `*.etl`, `*.pma`, `*_log.txt`…).
- LevelDB logs (`000003.log`), which hold data of Electron and Chromium apps, are always kept.
- The programs to close are added by Kleaner for well-known programs only: Winapp2 does not give them.
- Entries already covered by Kleaner's own catalog are dropped to avoid duplicates.
- Without the `RECURSE` or `REMOVESELF` flag, Kleaner does not go into sub-folders (`flat`), like Winapp2.
- The filter is applied again when Kleaner starts, so a hand-edited file cannot widen what is deleted.

## Updating

The first command also prints what is dropped, counted by reason. Review the difference in `winapp2.json` before committing it.

```bash
WINAPP2_INI=<path to Winapp2.ini> cargo test --manifest-path src-tauri/Cargo.toml --release winapp2::tests::regenerate -- --ignored --nocapture
cargo test --manifest-path src-tauri/Cargo.toml
# Dry run on this PC: lists what would be deleted, deletes nothing
cargo test --manifest-path src-tauri/Cargo.toml winapp2::tests::preview_real -- --ignored --nocapture
```

Kleaner makes no network request for this: the file is converted by a developer and shipped inside the exe.
