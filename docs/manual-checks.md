# Manual checks

## Select and replace, with the test tool (2026-12-31)

The owner ran `cargo run -p fixtype-selection --example probe` and reported that
all tests worked. The tool recorded 14 rounds: 7 replaced, 4 held back safely
(left on the clipboard), 3 with nothing selected.

| Check | Result |
|---|---|
| Discord, one line | Works, not sent |
| Discord, several lines | Works, up to 7 lines, not sent |
| Discord, @mention and emoji | Works. Discord copies a mention as plain `@name`, not as an ID |
| Discord, change channel before replacing | Held back, nothing pasted |
| Discord, selection cleared before replacing | Held back, nothing pasted |
| Clipboard kept | Works |

Not confirmed one by one yet: Notepad, browser, Word, VS Code with nothing
selected, Windows Terminal, and an app running as administrator. The final
checks cover them.

## The real popup in Discord, with a stand-in AI (2026-12-31)

The owner ran the app against `scripts/fake-ai.mjs` and reported that all six
checks worked.

| Check | Result |
|---|---|
| Replace swaps the text and sends nothing | Works |
| Popup has keyboard focus, and Esc closes it | Works |
| Holding Enter on Replace does not send the message | Works |
| Changing channel before Replace | Held back, notice shown |
| Pressing the hotkey again starts fresh | Works |
| Copy | Works |

## Final build (f164088), 2026-12-31

Checked by Claude in the release build:

- With no settings, FixType opens "Set up FixType" with the hotkey filled in.
- A close message sent to the hidden popup only hides it. FixType keeps running.

The owner installed it, was given the list below, and reported that all tests worked:

- Setup with a real Gemini key
- Discord: replace works, and what was copied before is still on the clipboard
- Rewrite in Notepad, then the hotkey twice in Discord with nothing selected: stays in Discord
- Alt+F4 on the popup, then the hotkey again
- VS Code with nothing selected: "Select some text first"
- A browser and Word (and a second monitor, if there is one)

Not confirmed yet. The owner was told these could wait:

- [ ] Terminal and administrator app are refused
- [ ] 150% scaling
- [ ] Offline, wrong key
- [ ] Uninstall removes "Start with Windows"
