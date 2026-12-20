# Privacy

Aural is built so your voice never leaves your PC.

## What Aural does

- **Transcribes locally.** Speech is recognised by a model running on your computer, in
  a separate Aural process.
- **Holds audio in memory only.** The microphone is opened when you press the hotkey (or
  run the microphone test) and closed when you let go. The recording is transcribed and
  discarded; it is never written to disk.
- **Types through the clipboard, privately.** Dictated text is placed on the clipboard
  marked so that Windows clipboard history (Win + V), cloud clipboard sync and clipboard
  monitors skip it; your previous clipboard text is put back afterwards. If Aural can't
  type into the window, the text is left on the clipboard for you to paste.
- **Shows words while you speak** (if on): the recording is streamed to the speech model
  on your PC as it happens; nothing else sees it, and it is still never written to disk.
- **Remembers the last transcript** in memory, so the tray menu can copy it again. It is
  gone when Aural quits.
- **Keeps a history of what you dictated** (text only, never audio) so you can search
  it, fix mistakes and learn words from your fixes. It is on by default, kept for 30 days,
  and can be turned off, shortened, or deleted (one entry or all) on the History page.
  Particular apps can be left out (for example a password manager) on the Writing page.
- **Counts your dictation** (numbers only: dictations, words, time spoken, which model
  and which app) for the summary on the History page. It can be turned off or reset.
- **Keeps a small diagnostic log on your PC** (`logs\aural.log`, at most three files of
  about 1 MB each): when the hotkey was pressed and released, which key cancelled a
  dictation, how long the recording was and how loud, and any error. Never audio, never
  what you said, never clipboard contents. It is never sent anywhere; Settings → About →
  **Open log folder** shows it, so you can look at it or attach it to a bug report
  yourself.
- **Tidies text on your PC.** Light tidy-up and the dictionary are plain rules. AI tidy-up
  uses a writing helper model that runs on your PC in its own Aural process.
- **Keeps undo safe.** After an AI rewrite is typed, Aural notes whether you have since
  pressed a key or clicked, so Ctrl + Alt + Z never removes your own typing. It keeps only
  a count and a yes/no, never which keys, and nothing is stored or sent.

## What Aural does not do

- No account, sign-in or licence server.
- No telemetry or crash reporting. The statistics above never leave your PC.
- No cloud AI: tidy-up, the dictionary and learning all run locally.
- No cloud speech recognition and no fallback to one.

## When Aural uses the network

Only when **you** click **Download** on the Models page or for the writing helper on the
Writing page (about 793 MB), or agree to the PC check's two small test models (about
75 MB). Aural then fetches the model
files from Hugging Face (`huggingface.co` and its download CDN) over HTTPS, at fixed,
versioned addresses, and checks each file's SHA-256 before using it. The model
catalogue is built into the app.

**New-version check (only if you say yes).** The first time you open Aural 0.3.5 it asks
whether to tell you about new versions; you can change the answer in General. If yes,
once a day Aural asks GitHub's public API for the latest release
(`api.github.com/repos/Aurathex/Aural/releases/latest`) with a generic `User-Agent:
Aural`, no cookies and no identifiers, and compares the version number on your PC. GitHub
sees an ordinary request from your IP address, as for any web page. Aural never
downloads or installs an update itself: **Download** opens the releases page in your
browser.

The settings window is a web view with no network access of its own (its content
security policy only allows talking to Aural itself).

## Files Aural keeps

| Where | What |
|---|---|
| `%LOCALAPPDATA%\Aural` | the program |
| `%LOCALAPPDATA%\com.aurathex.aural` | downloaded models (`models`, and `text-models` for the writing helper), your dictation history (`history.jsonl`, text only) and statistics (`stats.json`, numbers only), the PC check's results (`hardware.json`: speed and accuracy of each model on this PC, and a description of the processor, memory and graphics cards), the diagnostic log (`logs`) and the settings window's web view cache |
| `%APPDATA%\com.aurathex.aural\settings.json` | your settings (hotkey, microphone, model, startup, tidy-up, per-app settings, history) |
| `%APPDATA%\com.aurathex.aural\dictionary.json` | your dictionary and the suggestions learned from your fixes |
| `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Aural` | only if you turn on "Start Aural with Windows" |

**Delete Aural** (Settings → About) removes all of these.
