# ReelNotes plugins

A plugin adds to ReelNotes without becoming part of ReelNotes' source code, so a plugin can
be closed source even though ReelNotes is open source. There are two kinds:

- **Tab plugins** (format 2): a library (`.dll` on Windows, `.dylib` on a Mac) that ReelNotes
  loads and that draws **its own tab inside ReelNotes' window**, next to *Review* and *Edit*,
  with ReelNotes' library on the left. It can take files dragged from the library, react to
  right-click actions, open files in Review and show files in the library.
- **Program plugins** (format 1): a separate program that ReelNotes starts and talks to over
  standard input and output. Its tab or menu entry opens the program's own window.

## The package

A plugin is one file, `<id>.rnplugin`: a zip with `plugin.json` at the top and the plugin's
files.

```json
{
  "id": "example",
  "name": "Example",
  "version": "1.0.0",
  "description_is": "Stutt lýsing á íslensku.",
  "description_en": "A short description in English.",
  "api": 2,
  "library": { "windows": "example.dll", "macos": "libexample.dylib" },
  "tab": true,
  "actions": [
    { "id": "send", "label_is": "Senda í Example", "label_en": "Send to Example",
      "extensions": ["mp4", "mov", "jpg", "png"] }
  ]
}
```

- `id`: lower-case letters, digits, `-` and `_`. The plugin is installed in
  `<settings folder>/plugins/<id>/` (Windows: `%APPDATA%\Rynir\plugins\<id>\`, Mac:
  `~/Library/Application Support/Rynir/plugins/<id>/`). A newer package with the same id
  replaces the installed one; if the installed tab plugin is in use, the new version takes
  over the next time ReelNotes opens.
- `library` (tab plugin) or `run` (program plugin): the file for each operating system,
  relative to the package (no `..`). A plugin without an entry for this system can't be
  installed here.
- `api`: the format the plugin needs (2: tab plugins, 1: program plugins). ReelNotes refuses
  plugins that need a newer format.
- `actions[].extensions`: which files a right-click action is offered for; empty means every
  file.
- `updates` (optional): a public GitHub repository (`"owner/name"`) whose releases carry the
  plugin's packages, named `…-windows.rnplugin` and `…-mac.rnplugin`. When ReelNotes checks for
  its own updates (at start when that is turned on, *Help › Check for updates*, or *Plugins ›
  Check for plugin updates*) it looks there too and offers *Update <plugin> to <version>* under
  **Plugins**: one click downloads and installs it (a tab plugin in use takes over after
  *Restart ReelNotes*).

## Installing and sharing

- *Plugins › Manage plugins… › Install from file…* installs a package.
- Packages in `<shared folder>/_ReelNotes/plugins/` are offered to everyone who uses that
  shared folder: they appear under the **Plugins** menu as *Install* or *Update* (when newer
  than the installed one). *Offer… › Everyone at work* copies a package there.
- *Offer… › @name* offers a package to one person only: it is copied to
  `<shared folder>/_ReelNotes/plugins/for/<name>/` and appears, marked *(offered to you)*,
  only in the ReelNotes of the user with that name. When the same plugin is offered both
  ways, the newest version is shown.
- Only install plugins you trust: a plugin runs with your permissions.

## Tab plugins

A tab plugin is a Rust library (`crate-type = ["cdylib"]`) that depends on the crate in
[`plugin-api/`](../plugin-api) and draws with the same UI library as ReelNotes (egui; the
crate re-exports it and pins every shared crate to the exact version ReelNotes uses):

```rust
use reelnotes_plugin_api::{egui, Host, Plugin};

struct MyTab;

impl Plugin for MyTab {
    fn ui(&mut self, ui: &mut egui::Ui, host: &mut dyn Host) {
        ui.heading("Hello from a plugin");
        if let Some(files) = host.dragged_files() { /* show a drop target */ }
    }
    fn action(&mut self, action: &str, files: Vec<std::path::PathBuf>, host: &mut dyn Host) {}
}

fn create(_ctx: &egui::Context, _host: &mut dyn Host) -> Box<dyn Plugin> {
    Box::new(MyTab)
}
reelnotes_plugin_api::export_plugin!(create);
```

`Host` gives the plugin ReelNotes' language and user name, the folder open in the library, the
selected files, the files being dragged from the library (`dragged_files`, `take_dragged_files`
when they are dropped on the plugin), and lets it open a file in Review, show a file in the
library, show a notice, and find its own folder (`plugin_dir`) and a folder for its settings
(`data_dir`, kept through updates), and show a video with ReelNotes' player at a time its own timeline chooses (`video_frame`: the picture and sound, no controls). `tick` is called every frame, also while another tab is
open; `save` when ReelNotes closes. While the plugin's tab is open, its keys and files dropped
from Explorer/Finder are its own (ReelNotes keeps only the library's keys).

**Same compiler, same libraries.** The plugin's code runs inside ReelNotes and shares its UI
types, so both must be built with the same compiler (`rust-toolchain.toml` in ReelNotes pins
it), for the same target, with debug assertions on or off alike, and with the same
`plugin-api`. That is recorded in `FINGERPRINT`; ReelNotes compares the plugin's fingerprint
with its own before using it and shows a message instead of loading a plugin built for another
version. Build the plugin against the `plugin-api` of the ReelNotes version it is for. A panic
inside the plugin is caught on the plugin's side and switches the plugin off; ReelNotes keeps
running.

**One parking lot.** egui's locks (`parking_lot`) keep a table of threads waiting for a lock, and
the plugin library has its own copy of that code. A thread that waits through one copy is never
woken by an unlock through the other, so ReelNotes would freeze now and then. A tab plugin must
therefore replace `parking_lot_core` with a copy that forwards to ReelNotes' table: patch it
(`[patch.crates-io] parking_lot_core = { path = … }`) with parking_lot_core 0.9.12 plus a
`set_host(*const HostParkingLot)` that sends `park` / `unpark_*` to the functions in
`Host::parking_lot()` (see `HostParkingLot` in plugin-api for the layout), and call it first
thing in `create`.

## Program plugins

ReelNotes starts the program with `args`, in the plugin's folder, with these environment
variables: `REELNOTES_PLUGIN_API`, `REELNOTES_VERSION`, `REELNOTES_LANG` (`is` / `en`). It
then talks to the program with **one JSON object per line**: ReelNotes writes to the program's
standard input, the program writes to its standard output. Unknown messages and fields are
ignored on both sides.

ReelNotes → plugin:

| type | fields | meaning |
| --- | --- | --- |
| `hello` | `api`, `host`, `host_version`, `lang`, `user`, `shared_folder`, `library_folder` | Sent first, right after the start. |
| `show` | `library_folder` | The user clicked the plugin's tab or menu entry: bring the window forward. |
| `action` | `action`, `files` (absolute paths), `library_folder` | A right-click action from the library. |
| `host_closing` | | ReelNotes is closing. The plugin may stay open. |
| `quit` | | Close now (the plugin is being updated or removed). Closed by force after 4 s. |

Plugin → ReelNotes:

| type | fields | meaning |
| --- | --- | --- |
| `open` | `path` | Open this file in Review. |
| `reveal` | `path` | Show this file or folder in the library. |
| `toast` | `text`, `error` (true/false) | Show a short notice in ReelNotes. |
