# Privacy

Wiggle has no account, no telemetry and no update check. It does not connect to the internet by itself.

**What it sees**

| | When | What happens with it |
|---|---|---|
| Mouse movement | while it runs | Compared with a wiggle, then forgotten. Nothing is written down. Pause it from its icon near the clock. |
| The screen | when you capture, or choose *Show agent* | Saved as a PNG in `Pictures\Wiggle`, until you delete it. |
| Text in a picture | when you choose *Copy text* | Read by Windows on your computer, and put on the clipboard. The picture is not kept. |
| Title and program of the window under the pointer | when the ring opens | Given to the action you choose, if it asks for it. |
| The element under the pointer | when you choose *Show agent* | On the clipboard, and in `.wiggle\pointed.json` until the next time. Password fields are left out, but the screenshot shows whatever is on the screen. |
| Marked text and the clipboard | only for actions that use `{selection}` or `{clipboard}` | Given to that action. |
| Your keyboard | the shortcut, and <kbd>1</kbd>…<kbd>9</kbd>, <kbd>Enter</kbd>, <kbd>Esc</kbd> while the ring is open | Nothing else you type reaches it, except in its own panel. |

**What can leave your computer**

Only what an action sends, once you choose it:

- *Search the web* opens Google with the text you marked.
- *Ask Claude* starts Claude Code with your picture, which sends it to Anthropic.
- An agent you connected to `wiggle mcp` can read your captures and the last thing you pointed at, and passes them to whoever runs its model. Nothing is connected until you do it.
- Your own actions and plugins do what you wrote in them. A plugin can do whatever you can, so read one before you add it.

The clipboard belongs to Windows. If you switched on its history or its sync, copied pictures and texts go there too.

**What it keeps**

Actions and settings in `%USERPROFILE%\.wiggle`, captures in `Pictures\Wiggle`. `--install` adds the program in `%LOCALAPPDATA%\Programs\Wiggle`,
an entry in Start, and one in the registry (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`) that starts it with Windows. `--uninstall` takes these three away again.
Your actions, settings and captures stay until you delete the folders.
