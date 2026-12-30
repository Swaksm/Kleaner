# Changelog

Every change that users can see, newest first. Full release notes, downloads and SHA-256: [GitHub Releases](https://github.com/Swaksm/Kleaner/releases). The notes of each stable version are also in [docs/release-notes](docs/release-notes).

Versions follow [semantic versioning](https://semver.org/). Pre-releases (`-rc`) are test builds: they are listed under the version they led to.

## Unreleased

### Added

- **Automation**: cleanup tasks that run by themselves ([#8](https://github.com/Swaksm/Kleaner/issues/8)). Choose what to clean, then when: after Windows starts, every few hours or days, on a fixed day and time, or when an app closes. Each task shows exactly what it would delete before you turn it on. Four templates to start from (Light, Browsers, Developer, Gamer).
- **Task options**: keep recent files, empty only old items of the Recycle Bin, do nothing on battery or during a full-screen game, only run if there is enough to free, choose when to be notified.
- **Share your tasks**: export them to a small file and import them on another PC. Imported tasks arrive turned off, and the file can only name cleanups Kleaner already knows: never a path or a command.
- **Ctrl+K** finds any page or action by its name.
- The Kleaner icon at the bottom right of the screen shows the next task, and can pause all tasks.
- The Log can show only what tasks did.

### Changed

- **Simpler navigation**: 5 sections (Home, Files, Cleanup, Automation, My PC) with tabs, instead of a long list of pages ([#7](https://github.com/Swaksm/Kleaner/issues/7)). A window shown once after the update says where each page went.
- **Lighter pages**: one short sentence says what each page is for (“Learn more” shows the details), the useful button is the coloured one, and lists show the name of a file or folder first, its path below.
- **Home**: one button to scan, then one button to clean what is risk-free.
- After a cleanup, the result has its own screen.
- About is now inside Settings, and admin mode is always visible at the bottom of the sidebar.
- In a small window, the sidebar shrinks to icons.
- When Kleaner runs in the background, it no longer keeps a hidden window in memory.
- Clearer texts about tasks: they only run while Kleaner is running, so it can start by itself with Windows.

### Safety

- Tasks can only run risk-free cleanups. Heavy cleanups, those that need your opinion and Windows commands stay manual.
- A task never closes a program: if one is open, its cleanup is skipped and written in the Log.
- A task that fails 3 times in a row turns itself off.
- An imported or copied task can only be turned on after you have seen what it would delete.
- Your personal folders and the vital folders of Windows are never emptied, even if the `TEMP` setting of the PC points to one of them.
- Kleaner starts the tools of Windows by their full path: a fake `powershell.exe` placed next to the portable version is ignored.
- Administrator rights without a prompt (start with Windows, tasks) only for the version installed in Program Files.
- One-click update: the installer is locked from the moment its SHA-256 is checked until it starts.
- Quitting during a cleanup stops it properly and writes what was deleted in the Log.
- Restoring an entry of the programs list checks that the backup only contains such entries.

### Fixed

- **Import** (tasks): the button did nothing when Kleaner ran as administrator. It now opens the standard Windows file window.
- The tasks are no longer lost if their file is locked for a moment (antivirus, backup) when Kleaner starts.
- Emptying the Recycle Bin by date, or restoring a file from the Log, no longer leaves a small hidden record with the old name and folder of the file.
- One-click update and other actions no longer fail when Kleaner is started from PowerShell 7. Kleaner only uses the PowerShell commands that come with Windows, never modules added to your account.
- A damaged line in the Log no longer hides the others.

### Added to the catalog

- **Community catalog**: 1,291 cleanups instead of 1,165, from the latest Winapp2 (version 261121): logs and crash reports of Unreal Engine games, usage metrics of many browsers, OBS Studio, NVIDIA App and others. Nothing is ticked for you, as before.
- **Community catalog**: search a program by name; the list is sorted by program.
- Kleaner now asks to close well-known programs of the community catalog before cleaning them.

### Safety

- Files that Winapp2 excludes are now always kept, and so are the `.log` files that belong to the local database of Electron and Chromium apps.
- Logs and caches of security software (antivirus, firewall) are no longer in the community catalog.

## [1.3.3] - 2026-12-16

Pre-releases: 1.3.3-rc1.

### Added

- **Live progress while deleting**: the waiting window shows the file or folder being handled, with the number of files and the amount of data deleted, during cleanups and when removing old project folders. Thanks to [@Niketion](https://github.com/Niketion) ([#6](https://github.com/Swaksm/Kleaner/pull/6)).

### Safety

- **Cleanups delete exactly what was checked**: each file is opened once, Kleaner asks Windows for the real location of that open file, checks it is inside the allowed folder, then deletes that same file. A folder replaced by a link between the check and the deletion can no longer send the deletion somewhere else. Compared with the previous method on a real PC: same decision for all 16,421 files.
- **Interrupted move repaired from the Journal**: if Kleaner stopped in the middle of moving a folder to another drive (shutdown, crash), the Journal offers “Check and repair”. Kleaner compares both folders file by file, then puts the original back, or finishes the move if the copy is already complete. Nothing is deleted without an identical copy elsewhere; if the folders differ, nothing is changed.
- More safety tests: symbolic links, device and volume paths (`\\.\`, `GLOBALROOT`), `\\?\` paths with `..`, NTFS streams, hard links, trailing spaces and dots, 8.3 short names.

## [1.3.2] - 2026-11-26

Pre-releases: 1.3.2-rc1, 1.3.2-rc2.

### Added

- **Startup**: an on/off switch for each program ([#4](https://github.com/Swaksm/Kleaner/issues/4)).
- **Journal**: actions grouped by day, one readable line each; click a line to see what was done, the files, the error or the command output ([#5](https://github.com/Swaksm/Kleaner/issues/5)).
- **Run as admin**: a button always visible under the Kleaner logo.
- **Privacy policy** linked next to the update check option.

### Fixed

- A Windows user name or a scheduled task name with a typographic apostrophe (’) broke the one-click update, “Start with Windows”, startup tasks and the broken shortcuts search.
- **Tips** no longer suggests Kleaner's own portable exe as an old installer.
- **Journal**: a refused restore point shows Windows' message instead of a technical line.
- Buttons aligned in Scan and on Home; no horizontal scrollbar in Tips.

## [1.3.1] - 2026-11-19

### Fixed

- **Program leftovers** go to the Recycle Bin one folder at a time: one blocked folder no longer cancels the others ([#3](https://github.com/Swaksm/Kleaner/issues/3)).
- **Recycle Bin too small**: Kleaner checks that the whole selection fits before anything moves.
- **Tick everything shown** and **Untick all** in Program leftovers, Tips and Ghost entries.
- **Free space updates by itself** after every cleanup, Recycle Bin or move.

## [1.3.0] - 2026-11-16

A safety release: a full audit of everything that touches the disk. Pre-releases: 1.2.1-rc1, 1.3.0-rc1.

### Added

- **Waiting window during actions**: progress, the app stays still until the end; a cleanup can be stopped.
- **Windows support date by edition** (Enterprise, Education, LTSC); Windows 11 26H1 and 26H2 known.
- Apps that update themselves (Epic Games, Steam, Battle.net, EA app, Ubisoft Connect, GOG Galaxy) are no longer sent to winget.

### Fixed

- **Windows.old** deleted without `takeown` and `icacls` (they followed folder links into the running Windows and failed on some languages).
- **OneDrive and Dropbox** folders are no longer taken for links.
- **Recycle Bin**: a file that Windows would delete permanently is refused before anything moves.
- **Standard Windows account**: admin mode refused with a clear message.
- **Move to another drive**: files created during the move are copied, `desktop.ini` folders can be moved, an interrupted move is written to the Journal.
- **Journal**: Restore buttons of older actions no longer disappear.
- **Start with Windows**: the portable exe no longer starts with admin rights; uninstalling removes the task; opening Kleaner again shows the hidden window.
- An unreachable network drive no longer freezes the window; F5 and right-click no longer reload the app.
- **Cleanups**: Dart/Flutter, Maven (never ticked automatically), `.venv` (only next to a package list), old restore points (the most recent one kept on each drive), new empty folders in `%TEMP%`.
- Health check texts translated in every language.

## [1.2.0] - 2026-10-30

Pre-releases: 1.2.0-rc1 to rc3.

### Added

- **Tips**: old installers and `.iso` files in Downloads, archives already extracted, Steam games not played for 6 months.
- **Preinstalled apps**: remove Candy Crush, TikTok, News, Weather, Xbox… for the current account only, from a closed list.
- **Restore point before heavy cleanups** (ticked by default).
- **CompactOS** heavy cleanup.
- **Filters in Scan** by name, verdict or age.
- **Monthly reminder** of what the risk-free cleanups would free (start with Windows).
- Slow pages load in the background and keep their results; long sections fold into one line.
- 16 new rules with their official source in the verdict card.

### Fixed

- The window no longer freezes while many files go to the Recycle Bin.
- Cleanup estimate several times faster.
- The “Unknown” filter no longer shows every row while verdicts load.
- Duplicates no longer offers files inside a code project.
- **Clean risk-free** on Home ticks the items and lets you check them before starting.

## [1.1.2] - 2026-10-29

### Fixed

- Portable version on a PC without Microsoft WebView2: a clear message in the language of Windows, with a link to Microsoft's installer.

## [1.1.1] - 2026-10-24

### Added

- **Guided tour** on first launch, replayable from Settings.
- **Updates without the setup wizard** (installed version): only a progress bar, then Kleaner reopens.

### Fixed

- A `target` folder next to a `Cargo.toml` is recognised as a Rust build folder.
- “Move…” refuses folders that are part of a code project or contain one.

## [1.1.0] - 2026-10-24

### Added

- **Russian and Chinese (simplified)**: 8 languages, file explanations and cleanup texts included.
- **One-click update** (installed version), SHA-256 checked.
- **Leftovers right after an uninstall** made from Kleaner.
- **Move a large folder to another drive**, checked file by file, undoable from the Journal.
- **Space freed so far** on Home.

## [1.0.0] - 2026-10-22

The first stable version.

### Added

- **Cleanups**: Windows temporary files, browser caches (you stay logged in), Windows Update cache, Recycle Bin, crash dumps, and over 1,100 programs from the community catalog Winapp2. Nothing ticked in advance; “Clean risk-free” shows the exact list first.
- **A verdict for every large file**: safe to delete, uninstall it, breaks something, your files, system or unknown (Kleaner never guesses).
- Program leftovers, duplicates, old code project folders, photo and video browser, disk map.
- Startup programs, broken shortcuts, ghost entries in the programs list, read-only health and security check-up, Windows and app updates.
- Optional start with Windows: an icon near the clock warns when a drive is almost full.
- Installer (`kleaner-setup.exe`) and portable exe; first-launch assistant (language, theme, updates, startup).

## [0.1.0 previews] - 2026-10-13 to 2026-10-22

Test builds 0.1.0-rc1 to rc18, before the first stable version.

- First scan of all drives, cleanup catalog with a safety guard (permanent deletion only inside known cache folders, personal files to the Recycle Bin), Journal of every action.
- “Does it break?” verdicts, programs with their real size and last launch, Photos & videos with a viewer, duplicates, old projects, disk map, cleanup simulation.
- Program leftovers, OneDrive “Free up space”, Restore from the Journal, bug report, optional update check, report for an AI.
- Six languages (English, French, Spanish, German, Italian, Portuguese), drive selection, admin scan.
- Installer, first-launch assistant, start with Windows ([#2](https://github.com/Swaksm/Kleaner/issues/2)), broken shortcuts fix ([#1](https://github.com/Swaksm/Kleaner/issues/1)), navigation icons, Mica effect, swaks.org colours.

[1.3.3]: https://github.com/Swaksm/Kleaner/releases/tag/v1.3.3
[1.3.2]: https://github.com/Swaksm/Kleaner/releases/tag/v1.3.2
[1.3.1]: https://github.com/Swaksm/Kleaner/releases/tag/v1.3.1
[1.3.0]: https://github.com/Swaksm/Kleaner/releases/tag/v1.3.0
[1.2.0]: https://github.com/Swaksm/Kleaner/releases/tag/v1.2.0
[1.1.2]: https://github.com/Swaksm/Kleaner/releases/tag/v1.1.2
[1.1.1]: https://github.com/Swaksm/Kleaner/releases/tag/v1.1.1
[1.1.0]: https://github.com/Swaksm/Kleaner/releases/tag/v1.1.0
[1.0.0]: https://github.com/Swaksm/Kleaner/releases/tag/v1.0.0
[0.1.0 previews]: https://github.com/Swaksm/Kleaner/releases?q=0.1.0-rc&expanded=true
