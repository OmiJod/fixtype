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
