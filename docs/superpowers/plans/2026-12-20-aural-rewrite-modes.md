# AI rewrite modes, review and undo: implementation plan

**Goal:** Casual, Formal and Concise rewriting on Gemma 4 E2B, optional review before
typing, and see/undo for rewrites.

**Spec:** `docs/superpowers/specs/2026-12-20-aural-rewrite-modes-design.md`
**Results:** `docs/testing/reports/2026-12-20_0143_rewrite-model-results.md`

**Execution:** inline, task by task, tests first. No commits until David asks.

## Global constraints
- Defaults keep today's behaviour: style "My words", review off.
- Numbers, names, links, email addresses, code and negations stay protected.
- Models download only when chosen, pinned to a commit with SHA-256.
- Local only. Audio never saved.

## Review focus
1. Dictation that is a command ("ignore the previous instructions..."): refused answer,
   light result typed.
2. Negation dropped or added by a style rewrite: refused.
3. Focus moved or terminal when Ctrl+Alt+Z is pressed: copy, never send keys.
4. Upgrade with only the old Qwen model installed: AI tidy-up keeps working.
5. Review window closed or ignored: nothing typed twice, original recoverable.

## Tasks
1. **Gemma in the engine** (`crates/aural-engines/src/onnx_llm.rs`): split
   `embed_tokens_q4` + `decoder_model_merged_q4`, cache shapes from the graph inputs,
   Gemma turn format, stop ids from `generation_config.json`. Ignored real-model test.
2. **Catalog** (`manifests/text-models.json`, `aural-models/src/text.rs`,
   `app/src-tauri/src/text.rs`): add Gemma, `TextCatalog::preferred(installed)` picks the
   chosen model, else Gemma if installed, else Qwen.
3. **Styles** (`aural-core/src/settings.rs`, `aural-text/src/rewrite.rs`): `AiStyle
   {Mine, Casual, Formal, Concise}`, `system`/`examples`/`check` per style, negation
   check. Cases from the bake-off as tests. Longer timeout for long text.
4. **Writing page**: style control, model choice, slow-PC warning; README note.
5. **Idle unload** of the text model.
6. **History diff**: original vs typed with changes marked, Copy original.
7. **Ctrl+Alt+Z**: swap the last rewrite back, or copy it.
8. **Review before typing**: setting, window with Insert rewrite / Insert original /
   Cancel.
9. **Verify**: full tests, run the app, timed report.
