# Workers at full speed, and lighter ONNX sessions

Same PC, corpus and tool as `2026-12-v0.3.5.md` (Core Ultra 9 185H, 16 cores; RTX 4070
Laptop; AC power, Balanced plan).

## What changed

1. **Workers are no longer slowed down by Windows.** Windows runs processes without a
   window at reduced speed on this hybrid processor. Aural's speech and writing workers have
   no window. `aural-stt-protocol` now opts each worker out when it starts it.
2. **ONNX sessions run operators in sequence, on at most eight threads.** They used
   parallel execution with one thread per core, which adds a second thread pool that mostly
   waits. Processors with eight or fewer cores keep ONNX Runtime's thread count.
3. **No copying between tokens** in Moonshine tiny/base and the writing helpers: the
   key/value cache is handed from one step to the next.

## Before and after

Every 4th clip (25 clips), one variant at a time. "Before" runs as the app ran its workers.
All 200 transcripts are identical before and after. CPU s is processor time for the run.

| variant | p50 ms | p95 ms | CPU s | load ms |
|---|---|---|---|---|
| parakeet-tdt-0.6b-v3-int8 · processor | 1,233 → **441** | 3,009 → 1,199 | 137 → 58 | 4,092 → 3,151 |
| parakeet-tdt-0.6b-v2-int8 · processor | 1,179 → **433** | 2,863 → 1,154 | 132 → 58 | 4,041 → 3,130 |
| parakeet-tdt-0.6b-v3-int8 · DirectML | 1,797 → **1,082** | 2,646 → 1,722 | 53 → 35 | 8,467 → 4,687 |
| moonshine-tiny-int8 · processor | 726 → **288** | 2,269 → 716 | 82 → 36 | 2,259 → 1,114 |
| moonshine-streaming-small · processor | 1,365 → **423** | 5,128 → 1,877 | 172 → 94 | 1,936 → 1,444 |
| cohere-transcribe-03-2026-int4 · processor | 10,101 → **2,815** | 22,340 → 6,226 | 1,249 → 457 | 6,701 → 5,103 |
| whisper-large-v3-turbo-q5 · Vulkan | 204 → **170** | 350 → 254 | 9.8 → 5.9 | 2,345 → 2,683 |
| whisper-tiny.en-q8 · processor | 689 → 649 | 936 → 806 | 136 → 128 | 773 → 440 |

WER on all 100 clips is unchanged from 0.3.5: Parakeet v2 and v3 2.51%, Moonshine tiny
5.12%, Moonshine streaming 3.22%. Memory is unchanged within a few percent.

The installed 0.3.5 worker, started through Aural's own client (14 clips, two runs each):
median 1,404 and 1,476 ms before, 511 and 520 ms with the new worker and client.

## Writing helpers

20 test sentences, Formal style, through the real worker and client. All 40 answers are
identical before and after.

| model | median ms | slowest ms | load ms | peak MB |
|---|---|---|---|---|
| Gemma 4 E2B q4 | 10,453 → **3,046** | 15,859 → 4,674 | 8,266 → 5,622 | 1,565 → 1,564 |
| Qwen2.5 0.5B q4 | 2,738 → **804** | 4,253 → 1,276 | 6,209 → 4,102 | 1,839 → 1,837 |

## Notes

- Sequential execution makes Parakeet load about 0.9 s slower than parallel execution
  does at full speed (3.0 vs 2.1 s); it still loads faster than before.
- Bounded or disabled thread spinning, six threads, and one or two threads for Parakeet's small
  decoder brought no clear further gain.
- **Rejected:** shortening Whisper's 30-second window to the clip (`audio_ctx`). With 512
  frames of margin, large-v3-turbo's WER rose from 2.51% to 11.51%; with less, to 21-43%.
