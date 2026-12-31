<h1 align="center">Wiggle</h1>
<p align="center">Wiggle the mouse, and your own actions appear around it. For Windows 11.</p>

![The ring around the pointer, with the latest captures below it](docs/ring.png)

One small native program in Rust. No browser engine, nothing drawn until you wiggle.

## What it does

| Action | |
|---|---|
| **Capture** | Drag a box, click a window, or press <kbd>Enter</kbd> for the whole screen. The picture is ready to paste, and waits in the corner to be dragged into any program. |
| **Copy text** | Drag a box, and the text in it is on the clipboard. Read on your computer. |
| **Show agent** | Copies what you point at: program, window, the element under the pointer, and a screenshot with the place marked. Paste it to your agent. |
| **Ask Claude** | Drag a box, and Claude Code opens in a terminal, looking at it. Only there if `claude` is installed. |
| **Gallery** | Your captures. Choose several, copy them or their paths, drag them anywhere. |
| **Search the web** | For the text you marked. |

<kbd>1</kbd>…<kbd>9</kbd> choose from the ring, <kbd>Esc</kbd> or a click beside it closes it. <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>W</kbd> opens it without a wiggle.

## Your own actions

Choose **Customise** on the ring, then **New action**. Or put a file into `~/.wiggle/actions`; it is there the next time you wiggle.

```toml
name = "New issue"
icon = "bug"
open = "https://github.com/me/project/issues/new?title={selection:url}"
```

Every action has a `name` and does one thing:

| | |
|---|---|
| `open` | a link, file or folder |
| `run` | a program: `["wt.exe", "-d", "{home}", "claude"]` |
| `script` | PowerShell. `output = "copy"` or `"show"` does something with what it prints |
| `keys` | `"ctrl+shift+t"`, or several after each other: `"ctrl+k ctrl+c"` |
| `copy` | text for the clipboard |
| `paste` | text that goes where you are typing |

Optional: `icon` (a name from the picker, a code point such as `E70F`, or an emoji), `grab = "area"` or `"screen"` to take a picture first, and
`needs = "git"` to show the action only where that program is installed.

These are filled in: `{selection}` `{clipboard}` `{capture}` `{title}` `{app}` `{x}` `{y}` `{date}` `{time}` `{home}`. With `:url` they fit into a link.
Scripts get them as `$env:WIGGLE_SELECTION` and so on, so that no window title can turn into code. Take the same care with `run`: do not hand
`{title}` or `{selection}` to a shell.

**Plugins** are actions with a folder: `~/.wiggle/actions/weather/action.toml`, next to the scripts it uses. It runs in that folder.
A plugin can do whatever you can, so read one before you add it.

## For agents

*Settings → For agents* copies a command. Run it once in a terminal, and Claude Code knows Wiggle. Then “look at my last screenshot” and “fix this”, after *Show agent*, work without pasting. The server only reads captures and the last thing you pointed at.

## Build and install

```
cargo build --release
target\release\wiggle.exe --install
```

`--install` copies it to your programs and starts it with Windows; `--uninstall` takes it away. `wiggle help` lists the rest.
For trying things out next to the installed one, set `WIGGLE_HOME` to an empty folder, and use `cargo build --profile fast`.

| Crate | |
|---|---|
| `core` | the gesture, actions and settings, without any Windows code |
| `app` | the window, the ring, captures, the panel, the agent server |
| `compose` `motion` `shapes` | glass, springs and colours from [Smooth](https://github.com/fursonek/smooth), with small additions |

MIT or Apache 2.0, like the three crates from Smooth.
