# Fixes: strict refusal, undo safety, memory figure

2026-12-20 02:08 CST. Branch `feat/rewrite-modes`, not committed.

- "Don't forget to" rewritten as "Remember to" is now accepted. A real "not" elsewhere in
  the sentence is still protected.
- Ctrl + Alt + Z copies, and sends no keys, after any typed key or mouse click that
  followed the rewrite.
- Gemma memory shown in the app: 3.1 GB to about 2 GB. Measured peak inside Aural's
  model process: 1.54 GB working set (debug build, processor only, no graphics memory).

Passed: format, clippy (workspace, onnx and ggml workers), cargo tests, the real keyboard
hook test, 77 frontend tests, svelte-check.

Not tested: a real click or keypress blocking the swap in the running app; touchpad
tap detection.
