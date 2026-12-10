# ReelNotes

A small, fast video review and editing tool for teams that share videos on a network drive.

Everyone opens the same shared folder, watches the videos, draws on frames and writes notes
about what needs to change. The notes are stored next to each video in a plain JSON file, so
every computer — Windows or Mac — sees the same notes without any server or account.
A simple **Edit** tab lets you put clips together on a timeline and render them to one MP4.

Interface in **English** and **Icelandic**.

![Reviewing a video: drawings and notes on a frame](docs/screenshots/review.png)

![The Edit tab: clips on a timeline, ready to render](docs/screenshots/edit.png)

## Features

**Review**
- Library that works like Explorer/Finder: folder tree, address bar, back/forward, pinned folders,
  search, paste a path from Explorer/Finder.
- Frame-accurate player: play, step frame by frame, loop / ping-pong / once, timecode, zoom.
- Draw on frames: brush, arrow, circle, rectangle, line, text, laser pointer, eraser; colours and
  line widths; undo/redo.
- Notes on frames, addressed to people (`@name`), marked done, and an **Approve** button.
- Shared notes: one JSON file per video in a `_ReelNotes` folder beside it (notes from older
  versions in `_athugasemdir` are picked up automatically). Safe when many
  people save at once (short file lock, merge, retry), and picks up others' changes every 3 s.
- Export a change list as HTML with frame pictures.
- Compress videos with ffmpeg presets.
- Drag videos out of the library into Explorer/Finder, email or other apps.

**Edit**
- Drag videos from the library onto a timeline (or double-click them, or drop files from
  Explorer/Finder).
- Reorder clips, trim their ends, split at the playhead (`S`), duplicate (`Ctrl+D`), remove
  (`Delete`), undo/redo.
- Per clip: speed 0.25×–4×, volume, mute, fade in/out, colour (brightness, contrast,
  saturation, warmth), filters (Vivid, Warm, Cool, B&W, Faded, Noir) with strength, mirror and
  rotate 90°.
- Transitions between clips (dissolve, through black, wipe, slide) — click the join between two
  clips.
- Photos on the timeline (3 s by default) and freeze frame at the playhead (`F`).
- Text track: titles on the picture (`T`) with position, size, colour and a dark background.
- Music track: add a sound file under the video, with volume and fade in/out.
- Format: original, 16:9, 9:16 (Reels/TikTok), 1:1 or 4:5 — fit (black bars) or fill (crop);
  resolution (480p–4K), quality and frame rate. Text can have an outline.
- Timeline zoom (`Ctrl`+wheel), scrolling, and snapping to clip edges and the playhead
  (hold `Shift` to switch it off).
- Preview with sound, text and fades.
- **Render…** joins everything into one H.264/AAC MP4 with ffmpeg. The original files are never
  changed.

## Download

Get the latest version under **[Releases](../../releases/latest)**:

| File | For |
| --- | --- |
| `ReelNotes-Setup.exe` | Windows 10/11 installer (ffmpeg included) |
| `ReelNotes-Windows-portable.zip` | Windows without installing – unzip and run `ReelNotes.exe` |
| `ReelNotes.dmg` | macOS 11+, Apple Silicon and Intel (ffmpeg included) |

Installing on many Windows computers at once, with the shared folder already set:
`ReelNotes-Setup.exe /SILENT /FOLDER="\\server\Videos"`

Windows code signing: free code signing provided by SignPath.io, certificate by SignPath
Foundation (see [Code signing policy](#code-signing-policy)). Until a version is signed, and on
macOS where the app is not signed by Apple, the first start may show a warning:
on Windows click **More info → Run anyway**; on a Mac open *System Settings → Privacy & Security*
and click **Open Anyway**.

The included ffmpeg is a GPL build from [BtbN/FFmpeg-Builds](https://github.com/BtbN/FFmpeg-Builds)
(Windows) and [Martin Riedl](https://ffmpeg.martin-riedl.de) (macOS); its source is at
<https://ffmpeg.org>.

### Making a new release (for maintainers)

On GitHub: **Releases → Draft a new release**, enter a new tag such as `v0.3.0`, and click
**Publish release**. The *Build install files* workflow builds the files above on GitHub's own
Windows and Mac machines and attaches them to the release (takes about 15 minutes).

## Requirements

ReelNotes uses [ffmpeg](https://ffmpeg.org) (`ffmpeg` and `ffprobe`) to read and write video.
It looks for them next to the program, in the app bundle on macOS, in Homebrew folders and on
`PATH`. You can also set the folder in **Settings**.

- **Windows:** download an ffmpeg build (for example from <https://www.gyan.dev/ffmpeg/builds/>)
  and put `ffmpeg.exe` and `ffprobe.exe` next to `ReelNotes.exe`.
- **macOS:** `brew install ffmpeg`, or put static `ffmpeg`/`ffprobe` builds in
  `packaging/mac-ffmpeg/` before building so they are bundled into the app.

ffmpeg is a separate project under its own licence (LGPL/GPL) and is not part of this repository.

## Building from source

Install Rust from <https://rustup.rs>. On Windows use the MSVC toolchain
(`stable-x86_64-pc-windows-msvc`) with the Visual Studio C++ build tools.

```sh
cargo build --release
```

The program is `target/release/rynir-desktop` (`.exe` on Windows).

### Packaging

- **Windows folder:** `powershell packaging/build-windows.ps1` → `dist/ReelNotes-Windows`
- **Windows installer:** install [Inno Setup](https://jrsoftware.org/isinfo.php), then
  `powershell packaging/build-installer.ps1` → `dist/ReelNotes-Setup.exe`
- **macOS (.dmg, Apple Silicon + Intel):** `sh packaging/build-mac.sh` → `dist/ReelNotes.dmg`.
  The app is ad-hoc signed, so the first launch needs *System Settings → Privacy & Security →
  Open Anyway*.

## Useful command-line options

| Option | What it does |
| --- | --- |
| `--folder <path>` | Use this shared folder as the library home |
| `--open <video>` / `-o <video>` | Open a video for review |
| `--edit <video>` (repeat) | Open the Edit tab with these clips |
| `--edit a.mp4 --edit b.mp4 --render out.mp4` | Join clips into one file without a window |
| `--compress <preset> --open <video> --out <file>` | Compress without a window |
| `--lang en` / `--lang is` | Interface language |

## Code signing policy

Free code signing provided by [SignPath.io](https://signpath.io), certificate by
[SignPath Foundation](https://signpath.org).

The Windows files on the [Releases](../../releases) page (`ReelNotes-Setup.exe` and
`ReelNotes.exe` inside the portable zip) are built from this repository by GitHub Actions
(the *Build install files* workflow) and signed through the SignPath Foundation.

Team roles:

- Committers and reviewers: [Jonasunn](https://github.com/Jonasunn)
- Approvers: [Jonasunn](https://github.com/Jonasunn)

Every release must be approved by an approver before it is signed.

### Privacy

This program will not transfer any information to other networked systems unless specifically
requested by the user or the person installing or operating it. ReelNotes only reads and writes
video and note files in the folders you choose (for example a shared network drive). The
"Buy the author a coffee" button opens a web page in your browser only when you click it.

## Support

If ReelNotes is useful to you, you can [buy the author a coffee ☕](https://paypal.me/jonasunn)
(also under **Help** in the program).

## Licence

[MIT](LICENSE).
