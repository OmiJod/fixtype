<div align="center">
  <img src="src-tauri/icons/128x128.png" width="96" alt="" />
  <h1>FixType</h1>
  <p><strong>Fix your grammar or change your tone, right where you're typing on Windows.</strong></p>
  <p>Select text. Press a hotkey. Pick the version you like. Done.</p>

  <a href="https://github.com/OmiJod/fixtype/releases"><img alt="Latest version" src="https://img.shields.io/github/v/release/OmiJod/fixtype?color=ff8a65" /></a>
  <a href="https://github.com/OmiJod/fixtype/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/OmiJod/fixtype/total?color=ff8a65" /></a>
  <a href="https://github.com/OmiJod/fixtype/stargazers"><img alt="Stars" src="https://img.shields.io/github/stars/OmiJod/fixtype?style=flat&color=ff8a65" /></a>
  <a href="https://github.com/OmiJod/fixtype/commits/main"><img alt="Last update" src="https://img.shields.io/github/last-commit/OmiJod/fixtype?color=ff8a65" /></a>
  <a href="LICENSE"><img alt="MIT licence" src="https://img.shields.io/github/license/OmiJod/fixtype?color=ff8a65" /></a>

  <br /><br />
  <p><a href="https://omijod.github.io/fixtype/"><strong>Try it in your browser</strong></a> · <a href="https://github.com/OmiJod/fixtype/releases">Download</a> · <a href="https://omijod.github.io/fixtype/#video">Watch the video</a></p>
  <img src="docs/popup.png" width="460" alt="The FixType popup showing Professional, Casual, Social and Polite versions of a message, each with a Replace button" />
</div>

## Why FixType

- **Works where you type.** Discord, your browser, Word and almost any other app.
- **Every style at once.** Compare Professional, Casual, Social and Polite, then choose.
- **Replaces the text for you.** No website, no copying back and forth.
- **Never sends your message.** It swaps the text and leaves pressing Enter to you.
- **Your own AI.** Use a Google Gemini key, or Ollama on your own PC.
- **Small.** The installer is about 2 MB.

FixType is free and open source. It uses your own AI key, so there is no account
and no subscription.

## Use it

1. Select text in Discord, a browser, Word or almost any other app.
2. Press **Ctrl+Alt+R**.
3. Choose **Fix grammar** for one corrected version, or **Writing style** for
   Professional, Casual, Social and Polite versions together.
4. Press **Replace** on the one you want. **Ctrl+Z** in your app usually undoes it.

FixType never presses Enter for you. When you press Replace, it returns to the app
you started in and checks that the same text is still selected. If it isn't, for
example because you opened another chat, it doesn't paste. It puts the new text on
your clipboard and tells you to press Ctrl+V.

## Install

Download the installer from the [Releases page](https://github.com/OmiJod/fixtype/releases) and run it. It installs for your
Windows account only and doesn't need administrator rights. It asks you to accept the
[terms](src-tauri/installer/terms.txt) first.

Windows may warn about an "unknown publisher". That is because FixType isn't
signed with a paid certificate. If you prefer, you can build it yourself.

## Set up an AI

**Google Gemini.** In FixType's setup window, press **Get a free key**, create a
key in Google AI Studio, paste it in and press **Test key**. Google limits how much
you can use for free each day. You can see your limit in AI Studio.

**Ollama, on your own PC.** Install [Ollama](https://ollama.com) and download a
model. In FixType, choose **Use another AI**, keep the address
`http://localhost:11434/v1`, and press **Test connection**.

Other services that copy OpenAI's API work too. Their address must start with
`https`.

## Privacy

- Text is sent only when you choose Fix grammar or Writing style, and only to the
  AI you set up. FixType has no server, tracking or history.
- **With Gemini's free tier, Google may use your text to improve its products, and
  human reviewers may read it.** Don't use it on private or sensitive text.
- Google requires you to be 18 or older to use its API, and has rules about where
  and how it may be used. Read the
  [Gemini API terms](https://ai.google.dev/gemini-api/terms) before you start.
- With Ollama on your own PC, your text stays on your PC.
- Your key is encrypted so that only your Windows account can read it.

## Limits

- It handles up to 5,000 characters at a time.
- It doesn't work in terminals. It refuses the common ones, but it can't recognise
  a terminal *inside* another app, such as the one in VS Code. Don't press the
  hotkey there: FixType sends Ctrl+C, which can stop a running program.
- It can't work in apps running as administrator.
- Bold, colours and links in the selected text are lost when it is replaced.
- Discord copies an @mention as a plain name.
- Some code editors copy the whole line when nothing is selected. FixType recognises
  this in VS Code, but not in every editor.
- If Windows clipboard history is on, your selected text may appear in it.

## Build it yourself

You need [Rust](https://rustup.rs), [Node.js](https://nodejs.org) 22 or later, and
Microsoft's C++ Build Tools.

```powershell
npm install
npm run tauri build
```

The installer appears in `target\release\bundle\nsis`.

To run the tests:

```powershell
cargo test --workspace
npm test
```

A few tests use the real clipboard and put it back afterwards, so they only run when
asked:

```powershell
cargo test -p fixtype-selection --test clipboard -- --ignored --test-threads=1
```

`node scripts/fake-ai.mjs` starts a stand-in AI, so you can try the app without a
key.

## Licence

[MIT](LICENSE)
