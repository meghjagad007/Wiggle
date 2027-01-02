<p align="center"><img src="docs/images/banner.webp" width="100%" alt="The mouse is wiggled, and a ring of actions opens around the pointer"></p>
<h1 align="center">Wiggle</h1>
<p align="center">Shake the mouse, and your own actions appear around it. For Windows 11.</p>
<p align="center"><a href="https://github.com/meghjagad007/Wiggle/releases/latest">Download</a> · <a href="#your-own-actions">Make an action</a> · <a href="PRIVACY.md">Privacy</a> · <a href="CHANGELOG.md">What is new</a></p>

Screenshots, text out of pictures, a gallery, a hand for your coding agent, and whatever you add yourself, all where the pointer already is.
It is one native program of about a megabyte, written in Rust. No browser engine, no account, no telemetry, and nothing is drawn until you wiggle.

> **State: 0.1, early.** Tried on one PC with Windows 11 and one screen at 150 %. Several monitors and Windows 10 are untested.

## Capture, and drag it where it belongs

<p align="center"><img src="docs/images/share.webp" width="100%" alt="Wiggle, choose Capture, drag a box over the pictures of a shop, and drag the result into a chat"></p>

Drag a box, click a window, or press <kbd>Enter</kbd> for the whole screen. The picture is on the clipboard and waits in the corner to be dragged into any program.

## Show your agent what you mean

<p align="center"><img src="docs/images/agent.webp" width="100%" alt="Pointing at a crooked button, choosing Show agent, and pasting what it says"></p>

Point at something, wiggle, choose **Show agent** and paste. Your agent gets the program, the window, the name of the element under the pointer, and a screenshot with the place marked.

## Text out of anything

<p align="center"><img src="docs/images/text.webp" width="100%" alt="Dragging a box over a scanned recipe and pasting its text into a note"></p>

## What is on the ring

| Action | |
|---|---|
| **Capture** | A box, a window or the whole screen: ready to paste, ready to drag. |
| **Copy text** | The text in a box you drag, read on your computer. |
| **Show agent** | What you point at, in words and as a picture, for any agent. |
| **Ask Claude** | Drag a box, and Claude Code opens in a terminal, looking at it. Only there if `claude` is installed. |
| **Gallery** | Your captures. Choose several, copy them or their paths, drag them anywhere. |
| **Search the web** | For the text you marked. |
| **Whole screen** | The whole screen at once. |
| **Customise** | Switch actions on and off, put them in order, make new ones. |

<kbd>1</kbd>…<kbd>9</kbd> choose from the ring; <kbd>Esc</kbd> or a click beside it closes it. <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>W</kbd> opens it without a wiggle.

## Your own actions

<p align="center"><img src="docs/images/custom.webp" width="100%" alt="Making an action in the panel, and finding it on the ring"></p>

Choose **Customise** on the ring, then **New action**. Or put a file into `%USERPROFILE%\.wiggle\actions`; it is there the next time you wiggle.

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

These are filled in: `{selection}` `{clipboard}` `{capture}` `{title}` `{app}` `{x}` `{y}` `{date}` `{time}` `{home}` `{captures}` (the folder they are in). With `:url` they fit into a link.
Scripts get them as `$env:WIGGLE_SELECTION` and so on, so that no window title can turn into code. Take the same care with `run`: do not hand
`{title}` or `{selection}` to a shell, and do not begin `open` with them, because it also starts programs.

**Plugins** are actions with a folder: `.wiggle\actions\weather\action.toml`, next to the scripts it uses. It runs in that folder.
A plugin can do whatever you can, so read one before you add it.

## For agents

*Settings → For agents* copies a command. Run it once in a terminal, and Claude Code knows Wiggle. Then “look at my last screenshot”, or “fix this” after *Show agent*,
work without pasting. Any other program that speaks the Model Context Protocol can start `wiggle.exe mcp`. It only reads: the captures, and the last thing you pointed at.

## Get it

Download `wiggle.exe` from the [releases](https://github.com/meghjagad007/Wiggle/releases/latest) and start it. That is all; it waits near the clock.
To keep it, run this where you saved it. It copies Wiggle to your programs and starts it with Windows:

```
.\wiggle.exe --install
```

It is not signed, so Windows may warn the first time; `SHA256SUMS.txt` has its checksum. `--uninstall` takes it away again and leaves your actions and pictures. `wiggle help` lists the rest.

To build it yourself you need [Rust](https://rustup.rs) and the Visual Studio C++ build tools:

```
cargo build --release
target\release\wiggle.exe
```

For trying things out next to the installed one, set `WIGGLE_TRIAL` to an empty folder and use `cargo build --profile fast`.

| Crate | |
|---|---|
| `core` | the gesture, actions and settings, without any Windows code |
| `app` | the window, the ring, captures, the panel, the agent server |
| `compose` `motion` `shapes` | glass, springs and colours, from Smooth |

## Privacy

Wiggle does not connect to the internet by itself. Captures and settings stay on your computer until an action you choose sends them somewhere.
What it looks at, when, and where it keeps things: [PRIVACY.md](PRIVACY.md).

## Known limits

- Windows does not let it see the mouse or send keys while a program that runs as administrator is in front.
- `{selection}` goes through the clipboard. A text that was there is put back; a picture or files are not.
- Pictures are taken in the usual range of colours, so a screen with HDR switched on can look pale in them.

## Credit

The glass, the springs and the colours are three crates from **[Smooth](https://github.com/fursonek/smooth)** by [fursonek](https://github.com/fursonek)
and [its contributors](https://github.com/fursonek/smooth/graphs/contributors), which they share under MIT or Apache 2.0, with small additions of mine. If you like the look, get Smooth and star it.

Wiggle is a personal project and not affiliated with Smooth, Microsoft or Anthropic. Please do not take problems with it to them.
The program in the pictures is real; the shop, the chats and the recipe are made up.

## Licence

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), whichever you prefer.
Smooth as a whole is under the GPL 3.0. Wiggle only has the three crates of it that its authors share under MIT or Apache 2.0, with their licences next to them.

## Contributions

Found a problem or have an idea? [Open an issue](https://github.com/meghjagad007/Wiggle/issues). Please say which version of Wiggle and of Windows you have, and what you did before it happened.

This is a personal project, so answers can take a while and I do not take pull requests. You are free to fork it and make it your own.
