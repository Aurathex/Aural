# AI rewrite modes, review and undo

Approved by David on 2026-12-20.

## Why
AI tidy-up barely improves writing: by default it may only change punctuation and
capitals, the model is Qwen2.5-0.5B, and the check refuses most rewording.

## What
- **Style** (when Tidy up is AI): My words (default, today's behaviour), Casual, Formal,
  Concise. Each style has its own instructions, examples and acceptance check. Numbers,
  names, links, code and negations stay protected.
- **Review before typing**: a setting, off by default. When on, a window shows the
  dictated words next to the rewrite: Insert rewrite, Insert original, Cancel.
- **See and undo**: History shows original and rewrite with changes marked.
  Ctrl+Alt+Z puts the original back; when that is not safe (focus moved, terminal,
  too long ago) it copies the original instead.

## Model
Test Gemma 4 E2B first, then LFM3 1.7B, CoEdIT, GRMR-V3 and the IntelliScribe
proofreader, against the shipped Qwen2.5-0.5B. Writing quality decides; speed on the
processor and download size count against. Aural is not planned for sale, so
non-commercial model licences (CoEdIT) are acceptable.

## Approaches to undo
1. History only: safe, the user replaces text by hand.
2. **History plus Ctrl+Alt+Z (chosen).**
3. Review every rewrite: now the opt-in setting above, alongside 2.

## Speed and memory (added by David, 2026-12-20)
- Tune the chosen model as earlier releases did: 4-bit weights, reuse of the shared
  prompt, measured thread count, and freeing the model when idle (the speech model
  already does this).
- **Slow-PC warning**, on the Writing page where AI tidy-up and the model download are:
  running speech-to-text and an AI rewrite on a slow PC can cause long waits, lag in
  other programs or failures; Light tidy-up or Off avoid it. Shown to everyone, worded
  more strongly on PCs with little memory. The same note goes in the README.

## Test records
Every test run gets a dated, timed file in `docs/testing/reports/`.

## Not doing
Cloud rewriting; changing anyone's current output without them choosing a style.
