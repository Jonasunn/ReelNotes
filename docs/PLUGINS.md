# ReelNotes plugins

A plugin adds to ReelNotes without becoming part of it. It is a separate program that
ReelNotes installs, opens and talks to, so a plugin can be closed source even though
ReelNotes is open source: none of the plugin's code is built into ReelNotes.

## What a plugin can do

- Show up as a **tab** next to *Review* and *Edit* (and under the **Plugins** menu). Clicking
  it opens the plugin in its own window, or brings that window forward.
- Add **actions to the library's right-click menu** for the file types it handles. ReelNotes
  sends the chosen files (several when several are selected) to the plugin.
- Ask ReelNotes to **open a file** in Review, **show a file or folder** in the library, or
  show a short **notice**.

## The package

A plugin is one file, `<id>.rnplugin`: a zip with `plugin.json` at the top and the plugin's
program(s).

```json
{
  "id": "example",
  "name": "Example",
  "version": "1.0.0",
  "description_is": "Stutt lýsing á íslensku.",
  "description_en": "A short description in English.",
  "api": 1,
  "run": { "windows": "example.exe", "macos": "Example.app/Contents/MacOS/example" },
  "args": ["--reelnotes-plugin"],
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
  replaces the installed one.
- `run`: the program for each operating system, relative to the package (no `..`). A plugin
  without an entry for this system can't be installed here.
- `api`: the message format the plugin speaks (this document describes 1). ReelNotes refuses
  plugins that need a newer format.
- `actions[].extensions`: which files the action is offered for; empty means every file.

## Installing and sharing

- *Plugins › Manage plugins… › Install from file…* installs a package.
- Packages in `<shared folder>/_ReelNotes/plugins/` are offered to everyone who uses that
  shared folder: they appear under the **Plugins** menu as *Install* or *Update* (when newer
  than the installed one). *Offer to everyone…* copies a package there.
- Only install plugins you trust: a plugin is a program that runs with your permissions.

## Messages

ReelNotes starts the program with `args`, in the plugin's folder, with these environment
variables: `REELNOTES_PLUGIN_API` (1), `REELNOTES_VERSION`, `REELNOTES_LANG` (`is` / `en`).
It then talks to the program with **one JSON object per line**: ReelNotes writes to the
program's standard input, the program writes to its standard output. Unknown messages and
fields are ignored on both sides, so new ones can be added later.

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

Standard input closes when ReelNotes closes; a plugin should keep working without it.
