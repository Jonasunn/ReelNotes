# ReelNotes

A small, fast video review and editing tool for teams that share videos on a network drive.

Everyone opens the same shared folder, watches the videos, draws on frames and writes notes
about what needs to change. The notes are stored next to each video in a plain JSON file, so
every computer — Windows or Mac — sees the same notes without any server or account.
An **Edit** tab is a full timeline editor: clips, text, automatic captions, stickers, effects,
transitions, filters and export, saved as project files on the shared drive.

Interface in **English** and **Icelandic**.

![Reviewing a video: drawings and notes on a frame, the shared folder in the library](docs/screenshots/review.png)

![The Edit tab: a timeline with automatic captions made from what is said in the interview](docs/screenshots/edit.png)

![Pings: the bell shows who pinged you, in which folder, with Open video and Go to folder](docs/screenshots/pings.png)

## Features

**Review**
- Library that works like Explorer/Finder: folder tree, address bar, back/forward, pinned folders,
  search, paste a path from Explorer/Finder. The tree starts at *This PC* with every drive,
  local and network, so you can go all the way up and across drives.
- **Audio language and subtitles:** pick the audio track (e.g. Icelandic / English) and text
  subtitles from the file or a .srt/.ass/.vtt next to it; shown on the picture, also full screen.
- Frame-accurate player: play, step frame by frame, loop / ping-pong / once, timecode, zoom.
- Draw on frames: brush, arrow, circle, rectangle, line, text, laser pointer, eraser; colours and
  line widths; undo/redo.
- Notes on frames, addressed to people (`@name`), marked done, and an **Approve** button.
- **Pings:** type `@name` in a note (or pick people under *To:*) and they get a Windows/macOS
  notification and a count on the 🔔 bell, wherever they are in the library. ReelNotes finds
  everyone on the same local network who has it open (UDP port 47811, no server) and delivers
  the ping straight to their computer with a receipt. People who don't have ReelNotes open can
  still be pinged (pick them under *To:*, add another name, or type `@name`): the ping waits
  and is delivered the moment they open ReelNotes. Pings are also kept in `_ReelNotes/_pings`
  in the shared folder, so they arrive even if the sender's computer is off. Notifications can
  be removed from the bell one by one (×) or all at once.
  Windows asks once to allow ReelNotes on the network (choose *Private networks*); an
  all-users install adds the firewall rule itself.
- Shared notes: one JSON file per video in a `_ReelNotes` folder beside it (notes from older
  versions in `_athugasemdir` are picked up automatically). Safe when many
  people save at once (short file lock, merge, retry), and picks up others' changes every 3 s.
- Export a change list as HTML with frame pictures.
- Compress videos with ffmpeg presets.
- Drag videos out of the library into Explorer/Finder, email or other apps.
- Show only media (videos and pictures) or all files, as a list with thumbnails or as a
  *Details* table like Explorer (Name, Date modified, Type, Size; click a heading to sort).
- **Web videos** (in the Edit tab): paste a link from YouTube, TikTok, Vimeo, Instagram and more
  and the video is downloaded into the open library folder with yt-dlp (found on the computer or
  downloaded automatically the first time).
- Select several files with `Ctrl`/`Shift` + click to compress or delete them in one go.
- New folder (right-click in the list or the folder tree → *New folder…*).
- Move a video by dragging it onto a folder in the list or the tree (its notes go with it).
  Dragging it out of the window hands it to Explorer/Finder or another app.
- Windows Explorer: right-click an .mp4/.mov → **Open with ReelNotes** or **Compress for Púls
  Media** (added for the current user when ReelNotes starts; on Windows 11 under *Show more
  options*). If ReelNotes is already open, the file goes to that window.
- **Pictures** (JPG, PNG, WebP, TIFF, BMP) show up in the library like videos: draw on them and
  write notes the same way.
- **Remove metadata** from a picture (right-click in the library, the toolbar button, or
  Explorer → *Remove metadata (ReelNotes)*): a clean copy with the same name and format goes
  into a *Hreinsað* folder beside it, written from the pixels only — no C2PA, XMP, EXIF/GPS or
  AI labels, colour profile converted to sRGB, rotation kept. The original is unchanged.
- Delete a video (right-click → *Delete…*): it goes to the Recycle Bin / Trash together with
  its notes. On a network drive, which has no Recycle Bin, you're warned that it's permanent.

**Edit**
- Drag a video or picture from the library straight onto the timeline (a marker shows where it
  lands; above the main track it goes on an overlay track). Double-click a video in the library
  to play it in a small preview window (with sound and volume, a full screen button in the
  corner of the picture, and an *Add to timeline* button). Drop
  files from Explorer/Finder to put them at the end of the timeline.
- A video's subtitles and extra audio tracks (languages) come onto the timeline as their own
  layers (named by language) that can be shown/hidden or muted, and follow the video when it moves.
- Multi-track timeline: main track, overlays, text, stickers, effects and audio. Move, trim,
  split (`Ctrl+B`), copy/paste, delete, undo/redo, zoom (`Alt` or `Ctrl` + mouse wheel) and snapping. A scrollbar under the
  timeline moves through long projects, and dragging the playhead or a clip to the edge
  scrolls the timeline along.
- Per clip: position, scale, rotation, opacity, mirror; volume and fades; speed; colour
  adjustment and filters; transitions between clips; freeze frame.
- **Masks** (*Mask* tab): draw a mask on a clip with a Bezier pen right in the picture
  (click for points, click and drag for curves, click the first point to close, click on the
  line to add a point in between), with
  **feather** for a soft edge, invert, and rectangle/ellipse starting shapes. The mask follows
  the clip when it is moved, scaled or rotated, and the export looks the same as the preview.
- Text with a choice of fonts (or any font file), size, colour, bold, outline and a dark
  background. Text wraps so it always stays inside the picture.
- **Automatic captions** (*Text → Auto captions*): speech is recognised on the computer with
  [whisper.cpp](https://github.com/ggml-org/whisper.cpp) (Icelandic, English or detect). For
  Icelandic there is a model trained on ~1,000 hours of Icelandic speech by
  [Language and Voice Lab, Reykjavík University](https://huggingface.co/language-and-voice-lab/whisper-large-icelandic-62640-steps-967h)
  (CC BY 4.0), with far fewer mistakes. Voice detection
  ([Silero VAD](https://huggingface.co/ggml-org/whisper-vad)) finds where speech is, so the
  captions follow the speech, and each word is timed against the sound itself (whisper DTW),
  so the highlight box sits on the word being said. Every
  line can be rewritten, and all captions restyled at once. *Word by word* look: a few words
  at a time in capitals, with a coloured box that moves under each word as it is said (also
  in the exported video). Caption length and size follow the
  picture's shape (16:9, 9:16, 1:1 …).
- Picture shapes for social media (16:9, 9:16, 1:1, 4:3 …) or a custom size (width × height in pixels) and export to MP4/MOV with
  resolution, frame rate and quality.
- **Save / Open** edit projects (`.rnedit`, `Ctrl+S` / `Ctrl+O`). Media paths are stored relative
  to the project file, so a project on the shared drive opens on every computer. ReelNotes asks
  before closing with unsaved changes. The original video files are never changed.

**Updates**
- *Help → Check for updates…* compares the version with the latest GitHub release, downloads
  it and installs it (installer, portable zip or `.dmg`), then restarts.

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
video and note files in the folders you choose (for example a shared network drive).

On the **local network** ReelNotes announces itself (your ReelNotes name) every few seconds
so colleagues can ping you, and sends pings directly to their computers. Nothing leaves the
local network for this.

Things that use the internet, and only when you ask for them:

- **Help → Check for updates** asks GitHub (api.github.com) for the latest release of this
  repository and, if you choose to install it, downloads it from GitHub. An automatic check at
  start-up is off by default and can be switched on in the same window.
- **Automatic captions** downloads the speech recognition program
  ([whisper.cpp](https://github.com/ggml-org/whisper.cpp), from GitHub) and a speech model
  and a voice detection model (from Hugging Face) the first time you click *Create captions*. The speech itself is
  recognised on your own computer; no audio or text is sent anywhere.

## Support

If ReelNotes is useful to you, you can [buy the author a coffee ☕](https://paypal.me/jonasunn).

## Licence

[MIT](LICENSE).
