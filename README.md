# ReelNotes

**Video review, notes and editing for teams that share their videos on a network drive.**

🌐 **Website and downloads: [jonasunn.github.io/ReelNotes](https://jonasunn.github.io/ReelNotes/)**

ReelNotes is a desktop app for Windows and macOS for small video teams (it was made for an office of
10–15 people). Everyone opens the same shared folder, watches the videos frame by frame, draws on
the picture and writes notes about what needs to change. Colleagues get a ping when a note is meant
for them. When the changes are clear, the **Edit** tab lets you cut the video together, add text,
automatic captions and effects, and export it, all in the same window.

There is no server, no account and no cloud. Notes are small JSON files next to each video on the
shared drive, so every computer sees the same notes, and the program keeps working if the
internet is down. The interface is in **Icelandic** and **English**.

![Reviewing a video: drawings and notes on a frame, the shared folder in the library](docs/screenshots/review.png)

![The Edit tab: a timeline with automatic captions made from what is said in the interview](docs/screenshots/edit.png)

![Pings: the bell shows who pinged you, in which folder, with Open video and Go to folder](docs/screenshots/pings.png)

## What it does

### 1. A library that works like Explorer or Finder

- Folder tree that starts at *This PC* with every drive, local and network, plus an address bar
  (paste any path from Explorer/Finder, even a Mac path on Windows and the other way round),
  back / forward / up, breadcrumbs and pinned favourite folders.
- Search across a folder and all its subfolders.
- Show **only media** (videos and pictures) or **all files**. View them as a **list** with
  thumbnails and review status, or as a **Details** table like Explorer (Name, Date modified,
  Type, Size). Click a column heading to sort.
- Everyday file work without leaving the app: new folder, drag a video onto a folder to move it
  (its notes go with it), drag files out to Explorer, e-mail or other apps, select many with
  `Ctrl`/`Shift` + click, delete to the Recycle Bin (with a clear warning on network drives,
  where deleting is permanent).
- Right-click a video or picture in Windows Explorer → **Open with ReelNotes**,
  **Compress for Púls Media** or **Remove metadata**. If ReelNotes is already open, the file
  goes to that window.
- **Open with → ReelNotes** in Explorer (Windows) and Finder (Mac) for videos (mp4, mov, mkv,
  avi, webm, mxf, mts …) and pictures. ReelNotes is added to the list without becoming the
  default app; the file's folder opens in the library together with the file.

### 2. Review: watch, draw and write notes

- Frame-accurate player: play, step frame by frame, loop / ping-pong / once, timecode, zoom,
  full screen, volume.
- **Audio language and subtitles:** pick the audio track (for example Icelandic or English
  speech) and text subtitles from inside the file or a `.srt` / `.ass` / `.vtt` beside it. The
  last choice is remembered for the next film.
- Draw on any frame: brush, arrow, circle, rectangle, line, text, laser pointer and eraser,
  with colours, line widths and undo/redo.
- Notes on frames, addressed to people (`@name`), ticked off when done, and an **Approve**
  button. Each video's colour in the library shows where it stands: new, open notes, waiting
  for approval or approved.
- **Pictures** (JPG, PNG, WebP, TIFF, BMP) are reviewed the same way as videos.
- Export a **change list** as a web page with a picture of every frame that has a note, to send
  to someone outside the team.

### 3. Teamwork without a server

- Notes are saved in a `_ReelNotes` folder beside each video. Many people can save at the same
  time safely (short lock, merge and retry), and everyone sees the others' changes within a few
  seconds.
- **Pings:** write `@name` in a note, or choose people under *To:*. They get a Windows / macOS
  notification and a number on the 🔔 bell, with *Open video* and *Go to folder*. ReelNotes finds
  colleagues on the same local network by itself and delivers the ping straight to their
  computer with a receipt. Someone who doesn't have ReelNotes open gets the ping the moment
  they start it, because pings are also kept on the shared drive.

### 4. Edit: a full timeline editor

- Drag videos and pictures from the library straight onto the timeline. Double-click a video to
  play it in a separate preview window you can move to another screen.
- Multi-track timeline: main track, overlays, text, stickers, effects and audio. Move, trim,
  split (`Ctrl+B`), copy/paste, undo/redo, snapping, zoom with `Alt`/`Ctrl` + mouse wheel.
- Per clip: position, scale, rotation, opacity, mirror, volume and fades, speed, freeze frame,
  colour adjustment, filters and transitions.
- **Masks** drawn with a Bezier pen right on the picture, with feather, invert and
  rectangle / ellipse starting shapes.
- Text in many fonts (or any font file) with outline and background, always kept inside the
  picture.
- Subtitles and extra audio languages in a video come onto the timeline as their own layers,
  which can be shown, hidden or muted.
- **Automatic captions** recognised on your own computer with
  [whisper.cpp](https://github.com/ggml-org/whisper.cpp), including a model trained on about 1,000
  hours of Icelandic speech by the
  [Language and Voice Lab, Reykjavík University](https://huggingface.co/language-and-voice-lab/whisper-large-icelandic-62640-steps-967h)
  (CC BY 4.0). Voice detection ([Silero VAD](https://huggingface.co/ggml-org/whisper-vad)) and
  word timing keep the captions on the speech. Every line can be corrected, and the *Word by word*
  style highlights each word as it is said.
- **Web videos:** paste a link from YouTube, TikTok, Vimeo, Instagram, Facebook and many other
  sites, choose the quality (MP4 / H.264 by default, or audio only as MP3), and the video is
  downloaded into the folder that is open in the library. It uses
  [yt-dlp](https://github.com/yt-dlp/yt-dlp), the same tool as Stacher. If it isn't on the
  computer, it is downloaded automatically the first time.
- Picture shapes for social media (16:9, 9:16, 1:1, 4:3 …) or any custom size, and export to MP4
  or MOV with your choice of resolution, frame rate and quality.
- Projects are saved as `.rnedit` files with paths relative to the project, so a project on the
  shared drive opens on every computer. The original video files are never changed.

### 5. Handy extras

- **Compress videos** with ready-made settings, including a one-click button that makes a video
  small enough for a web banner (under 2.5 MB). Several videos can be compressed at once.
- **Remove metadata** from pictures: a clean copy without EXIF/GPS, XMP, C2PA or AI labels goes
  into a *Hreinsað* folder. The original is not touched.
- **Graphics card (GPU) acceleration:** tick *Use the graphics card* in **Settings** (or in the
  Export window) and export and compression use NVIDIA (NVENC), Intel Quick Sync, AMD (AMF) or
  Apple VideoToolbox to read and encode the video, often several times faster. ReelNotes tests
  which card works; if it fails it falls back to the processor by itself. Exact-size compression
  (like the 2.5 MB web banner) still uses the processor's two-pass encoding.
- **Plugins:** add their own tab inside ReelNotes, next to Review and Edit, with the library on
  the left, and actions in the library's right-click menu. Install one with *Plugins → Manage plugins →
  Install from file*, or put it in the shared folder (*Offer… › Everyone at work*, or *@name* for one
  person) so they can install it and its updates with one click. A plugin can be closed source; see
  [docs/PLUGINS.md](docs/PLUGINS.md) for how to make one.
- **Quiet updates:** *Help → Check for updates* downloads the new version from GitHub, installs it
  in the background without any installer windows or questions, keeps all settings, and
  reopens ReelNotes.

## Download

Get the latest version under **[Releases](../../releases/latest)**:

| File | For |
| --- | --- |
| `ReelNotes-Setup.exe` | Windows 10/11 installer (ffmpeg included) |
| `ReelNotes-Windows-portable.zip` | Windows without installing: unzip and run `ReelNotes.exe` |
| `ReelNotes.dmg` | macOS 11+, Apple Silicon and Intel (ffmpeg included) |

Installing on many Windows computers at once, with the shared folder already set:
`ReelNotes-Setup.exe /SILENT /FOLDER="\\server\Videos"`

The first time ReelNotes starts, Windows asks once whether it may use the network (for pings).
Choose *Private networks*. An all-users install adds the firewall rule by itself.

Windows code signing: free code signing provided by SignPath.io, certificate by SignPath
Foundation (see [Code signing policy](#code-signing-policy)). Until a version is signed, and on
macOS where the app is not signed by Apple, the first start may show a warning:
on Windows click **More info → Run anyway**; on a Mac open *System Settings → Privacy & Security*
and click **Open Anyway**.

The included ffmpeg is a GPL build from [BtbN/FFmpeg-Builds](https://github.com/BtbN/FFmpeg-Builds)
(Windows) and [Martin Riedl](https://ffmpeg.martin-riedl.de) (macOS); its source is at
<https://ffmpeg.org>.

### Making a new release (for maintainers)

Push a tag such as `v0.6.0` (or on GitHub: **Releases → Draft a new release** with a new tag).
The *Build install files* workflow builds the files above on GitHub's own Windows and Mac
machines and attaches them to the release (about 15 minutes).

## Requirements

ReelNotes uses [ffmpeg](https://ffmpeg.org) (`ffmpeg` and `ffprobe`) to read and write video.
The installers include it. Otherwise ReelNotes looks next to the program, in the app bundle on
macOS, in Homebrew folders and on `PATH`, or you can choose the folder in **Settings**.

- **Windows:** download an ffmpeg build (for example from <https://www.gyan.dev/ffmpeg/builds/>)
  and put `ffmpeg.exe` and `ffprobe.exe` next to `ReelNotes.exe`.
- **macOS:** `brew install ffmpeg`, or put static `ffmpeg`/`ffprobe` builds in
  `packaging/mac-ffmpeg/` before building so they are bundled into the app.

ffmpeg is a separate project under its own licence (LGPL/GPL) and is not part of this repository.

## Building from source

ReelNotes is written in Rust with [egui](https://github.com/emilk/egui). Install Rust from
<https://rustup.rs>. On Windows use the MSVC toolchain (`stable-x86_64-pc-windows-msvc`) with
the Visual Studio C++ build tools.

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
  and a voice detection model (from Hugging Face) the first time you click *Create captions*.
  The speech itself is recognised on your own computer; no audio or text is sent anywhere.
- **Web videos** contacts the site whose link you paste in order to download that video, and
  the first time downloads yt-dlp (and deno, which YouTube needs) from GitHub if they aren't
  already on the computer. Only download material that you have permission to use.

## Support

If ReelNotes is useful to you, you can [buy the author a coffee ☕](https://paypal.me/jonasunn).

## Licence

[MIT](LICENSE).
