<img src="docs/logo.svg" alt="Kleaner" width="96">

# Kleaner: free, open-source Windows cleaner

**English** · [Français](README.fr.md)

[![Release](https://img.shields.io/github/v/release/Swaksm/Kleaner?include_prereleases&label=release)](https://github.com/Swaksm/Kleaner/releases) [![License: MIT](https://img.shields.io/github/license/Swaksm/Kleaner)](LICENSE) [![Downloads](https://img.shields.io/github/downloads/Swaksm/Kleaner/total)](https://github.com/Swaksm/Kleaner/releases)

**Kleaner is a free, open-source disk cleaner for Windows 10 and 11 that tells you what you can delete, and what breaks if you do.**

**[Download Kleaner for Windows 10 and 11](https://swaks.org/kleaner/)** (installer or portable version, free).

![Kleaner in 30 seconds: scan, a verdict on every big file, a risk-free cleanup](docs/img/demo.gif)

It frees up disk space without guesswork: Kleaner scans your drives, explains what takes up the space, and cleans what is safe: caches, temporary files, leftovers of uninstalled programs, old project folders. You stay logged in everywhere and lose no files or settings.

| | |
|---|---|
| **Price** | Free, no paid version, no ads, no account |
| **License** | MIT, full source code in this repository |
| **Systems** | Windows 10 and 11, 64-bit |
| **Format** | Portable exe (nothing to install) or installer |
| **Privacy** | No telemetry; goes online only for the optional update check or when you click |
| **Languages** | English, French, Spanish, German, Italian, Portuguese, Russian, Chinese |
| **Built with** | Rust (Tauri 2), React, TypeScript |

[Download](#download) · [What it does](#what-it-does) · [Comparison](#kleaner-ccleaner-bleachbit-or-storage-sense) · [FAQ](#faq) · [Documentation](https://swaks.org/kleaner/docs/)

## Why Kleaner

- **It explains.** Every large file and folder gets a verdict (safe, clean with its tool, uninstall, breaks something, your files, system, unknown) with what it is, what happens if you delete it and how to free the space properly. 125 hand-written rules in [`knowledge.json`](src-tauri/knowledge.json); with no rule, the verdict is "unknown": Kleaner never guesses.
- **It is careful.** Your files only go to the Recycle Bin, and the Log can restore them. Permanent deletion is limited to a public list of caches ([`cleaners.json`](src-tauri/cleaners.json) and the filtered community catalog [`winapp2.json`](src-tauri/winapp2.json)) and to rebuildable project folders, enforced in Rust ([`guard.rs`](src-tauri/src/guard.rs)) and covered by tests. Nothing is ticked in advance, and "Preview the exact list" shows every file before anything is deleted.
- **It is private.** No telemetry, no account. Kleaner goes online only for an optional update check (off by default), or when you click: Windows Update, winget, installing an update. It never touches your passwords, cookies, sessions or history.
- **It knows developer, gamer and AI machines.** `node_modules`, `.venv`, `target`, `.gradle` in projects untouched for months (with the command that rebuilds them), Docker and WSL disks, Android emulators, Ollama, LM Studio and Hugging Face models, PyTorch and conda caches, game launchers (Steam, Epic, Riot, EA, Ubisoft, GOG, Battle.net) and Minecraft modpack instances. On the author's own PC: 25 GB of old project folders and 8 GB left by an uninstalled Arduino.

<p>
  <img src="docs/img/home.png" alt="Home: your drives and what you can free" width="49%"> <img src="docs/img/cleanup.png" alt="Cleanup: nothing ticked in advance" width="49%">
  <img src="docs/img/verdicts.png" alt="Files: the largest ones, each with its verdict" width="49%"> <img src="docs/img/programs.png" alt="Programs: real size, last launch, leftovers" width="49%">
  <img src="docs/img/automation.png" alt="Automation: your cleanup tasks and templates" width="49%"> <img src="docs/img/health.png" alt="Health & security: a read-only check-up" width="49%">
</p>

## What it does

- **Scan** the drives you choose: free space, largest files and folders, breakdown by type, a disk map. Sort by size, name or date, filter by name, verdict or age. In administrator mode on NTFS, Kleaner reads the file table directly (read-only): about 4 to 10 times faster (2 s instead of 8 to 21 s on a 420 GB system disk).
- **Cleanup**: 46 built-in items plus about 1200 from the community catalog, each saying what it removes and what changes for you. Heavy cleanups (Windows.old, DISM, CompactOS…) create a Windows restore point first. [Full list](docs/catalog.md).
- **Automation**: cleanup tasks that run every few days, on a fixed day and time, or when an app closes. Risk-free cleanups only, and each task shows exactly what it would delete before you turn it on. Export and import them.
- **Tips** (simple rules, no AI): installers downloaded more than 30 days ago, archives already extracted, Steam games not played for 6 months.
- **Old projects**, **duplicates**, **photos & videos** (with a built-in viewer): free space in the places only you can judge, with a safety net.
- **Programs**: uninstall with the official uninstaller, real size on disk, last launch date; find leftovers of uninstalled programs and dead entries in the list; remove preinstalled apps (Candy Crush, News, Xbox…) from a closed list, for your account only, reinstallable from the Store.
- **Startup**: what starts with Windows and how long the last boots took. Turning an item off deletes nothing and can be undone.
- **Health & security** (read-only): disks, battery, crashes, pending restart, antivirus, firewall, Secure Boot, BitLocker… Each alert opens the Windows screen that fixes it. Not an antivirus.
- **Broken shortcuts**, **Cloud** (OneDrive and Dropbox: keep large files online only), **Updates & drivers** (Windows Update and winget, on click).
- **Journal** of every action, **AI report** (optional, offline: a Markdown summary you paste into the AI of your choice), 8 languages, light and dark themes.
- **Move to another drive**: move a large personal folder; every copied file is checked before the original is removed, and the Log can put it back.

## Kleaner, CCleaner, BleachBit or Storage Sense?

| | Kleaner | CCleaner | BleachBit | Storage Sense |
|---|---|---|---|---|
| **Price** | Free | Free and paid versions | Free | Included in Windows |
| **Open source** | Yes (MIT) | No | Yes (GPLv3) | No |
| **Explains each large file: what it is, what breaks** | Yes | No | No | No |
| **Registry cleaner** | No, on purpose | Yes | No general one (some recent-file lists) | No |
| **Scheduled cleaning** | Yes, safe cleanups only | Paid version | Through Task Scheduler | Yes |
| **Linux version** | No | No | Yes | No |

Choose Kleaner to understand what takes up the space before deleting it. Choose Storage Sense for basic automatic cleaning with nothing to install, or BleachBit for Linux, file shredding or a command line. More detail: [a free, open-source alternative to CCleaner](https://swaks.org/guides/ccleaner-alternative.html).

## Download

1. Go to [Releases](https://github.com/Swaksm/Kleaner/releases) and download `kleaner.exe` and `kleaner.exe.sha256`.
2. Check the hash (PowerShell). It must match the content of `kleaner.exe.sha256`:

```powershell
(Get-FileHash kleaner.exe -Algorithm SHA256).Hash.ToLower()
```

3. Run `kleaner.exe`. Nothing to install: it is a portable exe. Requires 64-bit Windows 10 or 11.

Prefer an installer? Download `kleaner-setup.exe` instead (same check with `kleaner-setup.exe.sha256`): it installs Kleaner in Program Files with a Start menu shortcut, and uninstalls from *Windows Settings → Apps*. On first launch, Kleaner asks for the language, theme, update check and whether to start with Windows.

Or with Scoop:

```powershell
scoop bucket add kleaner https://github.com/Swaksm/Kleaner
scoop install kleaner/kleaner
```

**Windows warning (SmartScreen).** The exe is not signed yet (a certificate is expensive for a free project, and code-signing programs for open source ask for more stars first). Windows shows "Windows protected your PC": click *More info* then *Run anyway*. Some antivirus tools may react because Kleaner deletes files and can ask for admin rights. All the code is readable here, and the exe is built by GitHub Actions from it: the hash above proves you got that build.

## FAQ

### Is Kleaner safe to use?

Kleaner is designed so that a wrong click does not cost you your files. Personal files and program leftovers only go to the Recycle Bin. Permanent deletion is limited to a public list of caches and to project folders that your tools can rebuild. Nothing is ticked in advance, and links and junctions are never followed. Heavy items (Windows.old, hibernation, old restore points) change Windows itself: read what each one says first.

### Is Kleaner really free?

Yes. Kleaner is free and open source under the MIT license, with no paid version, no ads and no account.

### Will it log me out of websites or delete my passwords?

No. Browser cleanup only targets cache folders, never cookies, sessions, passwords or history.

### Does Kleaner clean the registry?

No, on purpose: it frees almost no space and can break programs. Kleaner writes to the registry only when you ask it to turn a startup item on or off, or to remove a dead program entry (backed up first).

### Can Kleaner delete Windows.old and clean WinSxS?

Yes, in administrator mode, as heavy cleanups. It removes Windows.old (you can then no longer roll back to the previous Windows version) and cleans WinSxS with DISM, Windows' own tool. Never delete WinSxS by hand.

### Can I undo a cleanup?

Files sent to the Recycle Bin can be restored from the Log until you empty it. Deleted caches cannot be restored, but programs rebuild them.

### Does Kleaner run in the background or clean automatically?

Only if you ask for it. You can create cleanup tasks (every week, at a fixed time, or when an app closes): each one shows what it would delete before you turn it on, and heavy cleanups are never allowed. Without a task, Kleaner cleans nothing by itself. Tasks only run while Kleaner is running, so it can start by itself with Windows if you want: no window, in the background. It also warns you when a drive is almost full.

### Does it work on Windows 7, 8, macOS or Linux?

No. Kleaner needs 64-bit Windows 10 or 11.

More answers: [troubleshooting](https://swaks.org/kleaner/docs/troubleshooting.html).

## Guides

Freeing up space on Windows, step by step:

- [Free up disk space on Windows 11 without breaking anything](https://swaks.org/guides/free-up-space-windows-11.html)
- [WinSxS, Temp, $WINDOWS.~BT: what can you delete?](https://swaks.org/guides/winsxs-temp-windows-bt.html)
- [A free, open-source alternative to CCleaner](https://swaks.org/guides/ccleaner-alternative.html)
- [How to delete Windows.old safely](https://swaks.org/guides/delete-windows-old.html)
- [hiberfil.sys: what it is and how to remove it](https://swaks.org/guides/hiberfil-sys.html)
- [AppData folder too big: what you can delete](https://swaks.org/guides/appdata-too-big.html)

## What Kleaner never does

- Act without your confirmation.
- Touch your passwords, cookies, sessions or history.
- Clean or "repair" the registry. It writes there only on your request, and only two things: the on/off switch of a startup item, and the removal of a dead program entry (saved to a .reg file first, restorable from the Log).
- Connect to the Internet behind your back: **no telemetry, no automatic updates**.
- Ask for admin rights unless you click "Full scan (admin)".
- Permanently delete anything outside the public cache list and the rebuildable project folders you select. Personal files only ever go to the Recycle Bin.

## Help make it better

- **Kleaner shows "unknown" for something you recognise?** Click its verdict, then *Propose a rule*: a GitHub form opens in your browser, pre-filled without your user name. You read it and decide whether to send it. See [docs/rules.md](docs/rules.md).
- **Bug?** *About → Report a problem* prepares a report with no personal paths.
- A cache that is missing from the catalog? Open an issue with the folder and a source showing it is safe to delete.

## Removing Kleaner

*Settings → Remove Kleaner* erases `%LOCALAPPDATA%\Kleaner` and `%LOCALAPPDATA%\com.swaksm.kleaner`. Then delete `kleaner.exe` (portable). With the installer, the Windows uninstaller opens right after. If you turned on *Start with Windows*, turn it off first in Settings.

## Code signing policy

- **Builds.** Every release file (`kleaner.exe`, `kleaner-setup.exe`) is built by GitHub Actions from the tagged source code of this repository ([.github/workflows/release.yml](.github/workflows/release.yml)), with its SHA-256 hash published next to it. Nothing is built or uploaded by hand.
- **Roles.** Committer and reviewer: [Matthieu Izac (Swaksm)](https://github.com/Swaksm), the only maintainer; changes from other contributors go through a pull request he reviews. Approver: Matthieu Izac, who approves each release.
- **Privacy.** This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it. Its only automatic network access is the optional update check (off by default), which reads the public list of releases on GitHub; Windows Update, winget and installing an update go online only when you click. [Privacy policy](https://swaks.org/kleaner/privacy/).
- **Signature.** Releases are not code-signed yet: see the SmartScreen warning above.

## Development

```bash
npm install
npm run tauri dev
npm test
npm run lint
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
npm run tauri build -- --no-bundle
```

Requirements: Node 22+, stable Rust, Visual Studio Build Tools (C++). Specification: [SPEC.md](SPEC.md) (French). Before each release: [docs/release-checklist.md](docs/release-checklist.md). The screenshots above come from a demo mode with fake data (`src/demo`):

```bash
npm run demo:build
npm run demo:shots
```

## Credits and licenses

Made by [swaks](https://github.com/Swaksm). MIT [license](LICENSE), no warranty.

The community catalog (`src-tauri/winapp2.json`) is derived from [Winapp2](https://github.com/MoscaDotTo/Winapp2) by the Winapp2 project, under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). See [WINAPP2-NOTICE.md](WINAPP2-NOTICE.md). Everything else is MIT.
