# Spike: background-noise removal with Inworld Voice Isolator (v1 realtime)

Date: 2026-12-15. Question: can Aural run `voice-isolator-v1-realtime` locally, fast enough
to clean the microphone while the hotkey is held, without making dictation slower?
Gate (v0.3.5 plan, 4.0): real-time factor (RTF) ≤ 0.5 on some class of PC → GO, offered
only there; otherwise NO-GO with the numbers.

**Verdict: NO-GO for v0.3.5.** Not real-time on any processor; on a strong graphics card
only with half-second blocks and only through a runtime Aural does not ship (CUDA). The
ONNX + DirectML route that Aural could ship is unmeasured, and it would at best match the
CUDA numbers below. Revisit when there is an official ONNX export or a smaller model.

## What was measured

- Upstream: `github.com/inworld-ai/voice-isolator` at `c73b3fa` (Apache-2.0), package
  `inworld-voice-isolation` 1.0.0. Weights `inworld/voice-isolator`
  `denoiser_realtime.safetensors` at revision `9b0285b3…`, SHA-256 `76598f05…ae0f`
  (matches the upstream registry), 222 MB.
- Model: 58.2 M parameters, 48 kHz, STFT n_fft 2048 / hop 480 (10 ms frames), width 512,
  8 heads, attention window 1,200 frames, look-ahead 0/2/4 frames. Measured with
  look-ahead 2 (20 ms) through the upstream `Stream` API, plain PyTorch (no
  `mamba-ssm` kernels), 10 s of audio.
- PC: Intel Core Ultra 9 185H (16 cores), RTX 4070 Laptop GPU 8 GB, on AC power.

| runtime | how audio is pushed | RTF | notes |
|---|---|---|---|
| PyTorch 2.11 CPU, 8 threads | 20 ms chunks (live) | **5.24** | 5× slower than real time |
| PyTorch 2.11 CPU, 8 threads | 0.5 s blocks | **3.07** | |
| PyTorch 2.11 CUDA 12.8, fp32 | 20 ms chunks | 1.62 | per-step launch overhead dominates |
| PyTorch 2.11 CUDA 12.8, fp32 | 0.5 s blocks | **0.21** | 1.2–1.4 GB graphics memory |
| PyTorch 2.11 CUDA 12.8, fp16 | 0.5 s blocks | 0.18 | |

RTF = processing time ÷ audio time; the gate is 0.5.

## Why that is NO-GO for Aural now

1. **Processors are out.** Even an ONNX Runtime export that ran 3× faster than PyTorch
   would sit near RTF 1–1.7 on this 16-core laptop CPU; typical PCs are slower. Live
   20 ms streaming is ~10× too slow.
2. **Graphics cards only with blocks.** Real time needs ~0.5 s blocks. That adds up to
   half a second of audio still to process at key-up (≈0.1 s of compute on this GPU),
   versus the plan's ~63 ms. It is acceptable only on strong discrete GPUs.
3. **The shippable runtime is unproven.** Aural cannot ship CUDA (size, driver coupling).
   The route would be an ONNX export with explicit attention and Mamba state tensors,
   run on DirectML. Upstream ships no ONNX. The export (windowed attention cache, Mamba
   scan, in-graph STFT at opset ≥ 17) plus parity to 1e-4 is a multi-day job. DirectML
   is usually slower than CUDA for small recurrent steps, so it would at best match the
   0.2 above.
4. **Memory.** 1.2–1.4 GB of graphics memory on top of the speech model.

Not done because the gate already fails on speed: ONNX export, parity check, WER with
and without noise on the noise-mixed corpus, Hugging Face hosting (that last one needs
David's approval in any case).

## If it is picked up again

- Prefer an official ONNX/streaming export from Inworld, or a smaller "lite" model.
- Target: RTF ≤ 0.5 on DirectML with ≤ 200 ms blocks on a mid-range GPU, and no WER
  loss on clean speech (> 0.3 points would fail the plan's bar).
- Licence notes still hold: Apache-2.0 code and weights; ship LICENSE + NOTICE (Inworld
  copyright, VocalSet / IndicVoices-R CC BY 4.0, VCTK ODC-By 1.0); state the conversion
  is modified by Aurathex; credit by name only, no logo, no implied endorsement.

Reproduce: scratch venvs outside the repo, `uv pip install -e <clone>` plus `torch`
(CPU) or the `cu128` wheel (CUDA), then the `Stream` timing loop above.
