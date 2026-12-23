# Aural

**Local voice dictation and AI writing tools for Windows. Your voice stays on your PC.**

[Download for Windows](https://github.com/Aurathex/Aural/releases/latest) · [Website](https://aurathex.github.io/Aural/) · [Report a problem](https://github.com/Aurathex/Aural/issues) · [Star the project](https://github.com/Aurathex/Aural)

![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-111111) ![Local processing](https://img.shields.io/badge/processing-local-111111) ![License](https://img.shields.io/badge/license-PolyForm%20Noncommercial-111111)

Local voice dictation for Windows. Hold a hotkey, speak, let go — your words are
transcribed **on your own PC** and typed into whatever app you're using.

- No account, no telemetry, no cloud audio. The network is used only when you
  download a speech model.
- Hold **Ctrl + Win** (changeable) to dictate. A small black pill shows it's listening.
- Speech models are downloaded from inside the app, never bundled.
- Made for English. (Parakeet v3, one of the optional models, also understands 24 other
  European languages.)
- Words appear above the pill as you speak, and the final text is typed when you finish.
- Optional tidy-up on your PC (light rules, or a writing helper model you choose to
  download), a personal dictionary, settings per app, and a searchable history with
  statistics that never leave your PC.
- AI tidy-up can keep your words or rewrite in a casual, formal or concise style. You can
  check each rewrite before it is typed (off by default), press **Ctrl + Alt + Z** within
  30 seconds to put your own words back, and see every change in History.

> **Slow or older PCs:** turning speech into text and rewriting it both run on your PC.
> Expect long waits, other programs lagging, or the rewrite being skipped. The larger
> writing helper is a 3.6 GB download and takes a few seconds per sentence even on a fast
> processor. Use Light tidy-up or Off if that happens.

## Download Aural

The **only** official download is the Releases page of the official repository:
<https://github.com/Aurathex/Aural/releases>

1. Open the latest release (currently
   [Aural 0.3.7](https://github.com/Aurathex/Aural/releases/tag/v0.3.7)).
2. Under **Assets**, download **`Aural_0.3.7_x64-setup.exe`** (the Windows installer,
   64-bit; for a newer release the version number in the name changes).

Aural runs on 64-bit Windows 10 (version 1809 or later) and Windows 11. It isn't in the
Microsoft Store or WinGet. Copies from anywhere else (mirrors, download sites, "cracked"
or "pro" versions, re-uploads) are not official. You may modify and share Aural for permitted noncommercial purposes under
[LICENSE.md](LICENSE.md). Commercial use requires separate permission from Aurathex.

### The installer is not code-signed

Aural's first releases are **not code-signed**. What that means for you:

- **Windows SmartScreen will probably warn you.** For a new, unsigned download, Windows
  usually shows **"Windows protected your PC"** and names the publisher as unknown. The
  warning is Windows saying it can't vouch for the file. It does not mean the file is
  known to be harmful, and it does not mean the file is safe either.
- **If you are not comfortable continuing, choose Don't run and stop.** That's a
  reasonable choice. Nothing about Aural requires you to take a risk you aren't happy
  with.
- **If you have checked where the file came from** (the steps below) and decide to
  continue, select **More info**, check that the file name is the one you downloaded,
  then select **Run anyway**. Don't click through security warnings for files whose
  origin you haven't checked.
- **Smart App Control** (Windows 11) blocks unsigned apps outright, with no option to
  continue. If it is on, Aural can't be installed for now. We don't recommend turning
  Smart App Control off just for Aural.
- **Antivirus software may hold Aural for analysis.** In testing, one antivirus product
  sandboxed the unsigned uninstaller, which then appeared to hang. Let your antivirus
  finish its check, or use its own tools to review the file. Don't turn protection off
  unless you have verified the download.

### Check the download before you run it

1. **Source.** The address bar showed `https://github.com/Aurathex/Aural/releases/...`
   when you downloaded it.
2. **Hash.** Compare the installer's SHA-256 with the line for it in `SHA256SUMS.txt`
   on the same release page:

   ```powershell
   Get-FileHash .\Aural_0.3.7_x64-setup.exe -Algorithm SHA256
   ```

3. **Build provenance.** Each release installer is built by the repository's public
   release workflow, which publishes a signed build attestation. With the
   [GitHub CLI](https://cli.github.com/) you can check that the file you have is exactly
   what that workflow built, and from which commit:

   ```powershell
   gh attestation verify .\Aural_0.3.7_x64-setup.exe --repo Aurathex/Aural
   ```

### Inspect it yourself, or ask an AI coding agent to

The complete source is public. Before installing you can read it yourself, or point an
AI coding agent (for example Claude Code) at the repository and ask it to review it.
Worth looking at:

| What | Where |
|---|---|
| What the installer and uninstaller do | `app/src-tauri/tauri.conf.json`, `app/src-tauri/windows/hooks.nsh` |
| How releases are built and published | `.github/workflows/release.yml`, `docs/releasing.md` |
| Every dependency, pinned | `Cargo.lock`, `app/package-lock.json`, `rust-toolchain.toml`; policy in `deny.toml` |
| Where speech models come from, with their SHA-256 | `manifests/catalog.v2.json` (Hugging Face URLs pinned to exact commits) |
| What Aural sends over the network (only model downloads) | `PRIVACY.md`, `crates/aural-models/src/download.rs` |
| Keyboard hook, clipboard and text insertion | `crates/aural-platform/src/` |
| Third-party licenses | `THIRD_PARTY_NOTICES.md` |

A prompt you could use: *"Review github.com/Aurathex/Aural at tag v0.3.7. Check what the
installer and uninstaller change on my PC, every network request the app can make,
where speech models are downloaded from and how they are verified, how the keyboard
hook and clipboard are used, and whether the release workflow could ship anything other
than what is in the repository."* An AI review is a useful second look. It is not a
guarantee.

## Install

1. Double-click **`Aural_0.3.7_x64-setup.exe`**. If Windows SmartScreen warns you, see
   [The installer is not code-signed](#the-installer-is-not-code-signed) above.
2. Follow the installer. It installs Aural **for your Windows user only** and doesn't
   need administrator rights. The default folder is `%LOCALAPPDATA%\Aural`.
3. Aural's windows use Microsoft Edge WebView2, which is part of Windows 11 and most
   Windows 10 PCs. If it's missing, the installer downloads and installs it, so keep the
   PC online.
4. On the last page, leave **Run Aural** ticked to start it now. Tick **Create desktop
   shortcut** if you want one. Aural is always added to the Start menu.

To start Aural later, open the Start menu and choose **Aural**. It runs in the
notification area (bottom-right, next to the clock): click its icon, or right-click it
and choose **Open Aural**, to see its window; **Quit Aural** closes it completely.

## First run

1. Aural opens on **Models** with **Test my PC**. Nothing runs until you click it: it
   measures your processor and graphics card with two small test models (about 75 MB)
   and then shows the model that suits this PC, with the expected wait, accuracy in
   plain words and a **Download and use** button. Downloads are checked against a fixed
   SHA-256 before use.
2. Click into any app, hold **Ctrl + Win**, speak, let go. The text appears where your
   cursor is.
3. Closing the window keeps Aural in the notification area. Turn on **Start Aural with
   Windows** under General if you want it there after every sign-in.

If something goes wrong the pill says so briefly, for example "Mic blocked" (Windows
privacy settings), "No model", or "Copied: press Ctrl+V" when Aural couldn't type into the
window (admin apps, or you switched windows) and left the text on your clipboard. When
nothing is typed for an ordinary reason it says that too: "Hold a little longer",
"Cancelled: key press", "Didn't hear anything".

## Update

New versions are published on the [Releases page](https://github.com/Aurathex/Aural/releases).
From 0.3.5 Aural can tell you when one is out: it asks once, and you can change it under
General. If you say yes, it checks GitHub once a day (see [Privacy](PRIVACY.md)) and shows
the new version in the tray and on About. It never downloads or installs anything itself.

1. Download the new `Aural_<version>_x64-setup.exe` from the Releases page and, ideally,
   check it as described above.
2. Run it. If Aural is still running, the installer offers to close it (or quit it first:
   right-click the notification-area icon → **Quit Aural**).
3. When the installer says an older version of Aural is installed, keep the recommended
   **Uninstall before installing** and continue.

Your settings, history and downloaded models are kept, and "Start Aural with Windows"
stays as it was.

## Uninstall

- **Windows 11:** Settings → Apps → Installed apps → **Aural** → **⋯** → Uninstall.
- **Windows 10:** Settings → Apps → Apps & features → **Aural** → Uninstall.

The uninstaller removes the program and the "start with Windows" entry. Its **Delete the
application data** box decides what happens to your data: leave it unticked to keep
your settings, history and downloaded models (for example if you'll reinstall later), or
tick it to remove them too.

To remove everything from inside the app instead: open Aural → **About** → **Delete
Aural** (type `YES, DELETE` to confirm). It removes the app, every downloaded model,
your settings, history and dictionary, and the startup entry.

## Documentation

- [Privacy](PRIVACY.md) · [Security](SECURITY.md) · [Licensing](docs/LICENSING.md)
- [Building on Windows](docs/building-windows.md) · [Releasing](docs/releasing.md)
- [Design spec](docs/superpowers/specs/2026-09-25-aural-design.md) ·
  [Benchmark tool](tools/bench/README.md)

## License

Aural is **source-available**, under the [PolyForm Noncommercial License 1.0.0](LICENSE.md).
Modification and redistribution are allowed for permitted noncommercial purposes.
Commercial use requires separate permission from Aurathex. See [licensing](docs/LICENSING.md).
Speech models and
third-party components keep their own licenses ([THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)).

## What is new in 0.3.7

- **Much faster.** Windows was slowing Aural's background speech engine down because it has
  no window. It now runs at full speed and does less work. On the reference PC a typical
  sentence takes about a third of the time with Parakeet (1,233 → 441 ms) and with the
  larger writing helper (10.5 → 3.0 s), with the same words as before. Whisper on a
  graphics card gains less (204 → 170 ms).
- **Less strain on your PC.** Parakeet, Moonshine and Cohere use about half the processor
  time or less.
- **Safer AI rewrites.** A rewrite that drops a "not", changes an amount or a time, or
  changes a name is refused, and your own words are typed instead.
- **Reviews wait in line.** Dictating again while a rewrite waits for your approval no
  longer replaces the first one, and each goes to the app it was meant for.
- **Dictate from Aural's own window.** The hotkey did nothing while one of Aural's windows
  was in front. It now works there too.
- **Undo is more careful.** Ctrl + Alt + Z is only taken while there is a rewrite to undo,
  and is never sent after a paste that couldn't be confirmed.

Your own numbers depend on your PC: see the
[measurements](docs/benchmarks/2026-12-21-worker-speed.md) and
[0.3.7 readiness](docs/release/v0.3.7-readiness.md).

## What is new in 0.3.6

- **Writing styles.** With AI tidy-up on, keep your own words (the default, as before)
  or have them rewritten as **Casual**, **Formal** or **Concise**.
- **A better writing helper.** Gemma 4 E2B, an optional 3.6 GB download that uses about
  2 GB of memory on the processor. The small helper still works.
- **Check before typing** (off by default): see your words beside the rewrite and choose.
- **See and undo.** History marks what changed. **Ctrl + Alt + Z** within 30 seconds puts
  your own words back; after you type or click, or in a terminal, it copies them instead.
- **Fixed:** "Free memory when not dictating" was never saved. The writing helper now
  frees its memory when idle too.

A rewrite can still change meaning or add a word or two, so check important messages.
Slow PCs will have long waits. For validation and limitations see
[0.3.6 readiness](docs/release/v0.3.6-readiness.md).

## What is new in 0.3.5

- **No more false "Check target input".** Many apps (browsers, Electron apps such as VS
  Code, terminals) read pasted text without identifying themselves, which Aural used to
  miss: it waited three seconds on "Transcribing" and then warned although the words were
  typed. Such a read right after the paste keys now counts, and the pill clears as soon
  as the text is taken.
- **The pill always says why.** A too-short press, a cancelling key or a silent
  microphone each get a short message instead of the pill just vanishing. Shift, Alt
  and media keys no longer cancel a dictation. A small local diagnostic log (no audio,
  no text) helps with bug reports: About → **Open log folder**.
- **Test My PC, reworked.** Starts only when you click, shows its steps, progress and
  time left, and ends with one clear recommendation you can download and switch to in
  one click. It never recommends a model that makes you wait more than 1.5 s.
- **Leaner model line-up.** Kept: Parakeet TDT 0.6B v2 (English default) and v3 (25
  languages), Moonshine Streaming small (live text), Whisper large-v3-turbo (best with a
  graphics card) and Cohere Transcribe (most accurate, slower). Retired: Moonshine base,
  Moonshine Streaming tiny, Distil-Whisper large-v3.5, Whisper small.en and base.en.
  If you use one of them it keeps working; Models lists it under **Retired** with a
  one-click switch.
- **Faster Whisper on graphics cards.** large-v3-turbo on the reference RTX 4070:
  276 → 136 ms per sentence and 1.3 → 0.9 GB of graphics memory, same accuracy.
- **Frees memory when idle.** The speech model rests after 10 minutes without
  dictation (Models page; "Never" available) and loads again while you speak.
- **Optional new-version notice.** Asked once; a daily check of GitHub; nothing installs
  by itself.

For validation and limitations see [0.3.5 readiness](docs/release/v0.3.5-readiness.md).

## What is new in 0.3.1

- **AI touch-up for selected text:** select a sentence or paragraph, press
  **Ctrl + Alt + T**, review the local AI suggestion, and choose **Apply**.
  Paragraph breaks are preserved. No text is replaced without approval. Download
  the small writing helper in Writing settings if it is not installed. You can
  disable the shortcut there. Selected text is limited to 3,000 characters and
  supported inputs must expose a verifiable selection destination. Keep the original
  document open; cancel and capture again if you switch its tabs or documents
  while the preview is open.
- **Cohere Transcribe:** an optional local INT4 speech model, verified on Windows
  through the CPU worker. About 2 GB download; English is supported by this adapter.
  No Cohere GPU support is claimed for this release.
- **Terminal delivery:** recognized terminals use their paste shortcut; configure
  Terminal paste for VS Code or Cursor in Writing → Apps. Overrides apply to the
  whole host app. Aural does not press Enter or submit prompts.
- **Clipboard reliability:** unrelated background readers do not count as a
  successful paste into the target. A newer user copy is preserved during recovery.
- **License:** PolyForm Noncommercial License 1.0.0, allowing modification and
  sharing for permitted noncommercial purposes.

For exact validation and limitations see [0.3.1 readiness](docs/release/v0.3.1-readiness.md).

## Help Aural grow

If Aural is useful, [star the repository](https://github.com/Aurathex/Aural),
share the official download, and report a real workflow you would like improved.
Stars help others discover the project; detailed bug reports help improve it.
