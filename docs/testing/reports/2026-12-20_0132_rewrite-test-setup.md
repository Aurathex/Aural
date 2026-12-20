# Rewrite model test: setup

2026-12-20 01:32 CST. Branch `feat/rewrite-modes`. No app code changed yet.

## Machine
Intel Core Ultra 9 185H, 15.4 GB RAM. All model tests run on the processor. Speed on
slower PCs will be worse; these numbers do not predict it.

## Candidates, in test order
| model | download | source | licence |
|---|---|---|---|
| Gemma 4 E2B (4-bit ONNX) | ~3.6 GB | onnx-community/gemma-4-E2B-it-ONNX | Apache 2.0 |
| LFM3 1.7B (4-bit ONNX) | ~1.6 GB | LiquidAI/LFM3-1.7B-ONNX | LFM Open License 1.0 |
| CoEdIT large | ~3.1 GB | grammarly/coedit-large | CC BY-NC 4.0 |
| GRMR-V3 1.7B | ~3.4 GB | qingy2024/GRMR-V3-Q1.7B | Apache 2.0 |
| IntelliScribe proofreader 1.5B (4-bit ONNX) | ~1.2 GB | kingman7785/intelliscribe-proofreader-pro-q4 | Apache 2.0 |
| Qwen2.5 0.5B (shipped, baseline, 4-bit ONNX) | ~0.8 GB | onnx-community/Qwen2.5-0.5B-Instruct | Apache 2.0 |

## Method
20 dictated lines (`tools/bench/rewrite/cases.py`) in Casual, Formal and Concise.
Automatic checks: names, numbers, email and "not" kept; no reply instead of rewrite;
length in range; no slang in Formal. Every output is also read by hand, because the
automatic checks cannot judge writing quality. Grammar-only models are scored only on
grammar fixing.

Then, for the best models: thread count, quantisation, prompt cache reuse, peak memory
and load time.
