# Rewrite modes: build verification

2026-12-20 01:56 CST. Branch `feat/rewrite-modes`, not committed.

## Passed
- `cargo fmt --check`, `cargo clippy -D warnings` (workspace and the onnx / ggml worker
  crates) and `cargo test`.
- Frontend: 77 tests, svelte-check with no warnings, production build.
- Gemma inside Aural's engine (ONNX Runtime): loads and tidies.
- Gemma through the real worker, "My words" style: 19/20 accepted, mean 2.5 s,
  p95 7.8 s (Qwen2.5 0.5B in September: 18/20).
- Gemma selected-text touch-up: two paragraphs in 8.0 s, numbers and breaks kept.
- Catalog download links: all 7 files answer with the expected size.
- Gemma's test outputs replayed through the new style check: typed 19/20 Casual, 19/20
  Formal, 16/20 Concise (measured before the last change to the refusal phrases; the
  rest fall back to light tidy-up).
- Writing page, review window and History changes view looked at in the design preview
  (demo data).

## Not tested
- The real app with a microphone: dictating, the review window inserting into another
  program, Ctrl + Alt + Z, idle unload and reload.
- Downloading Gemma through the app's own button.
- A slow or low-memory PC.
