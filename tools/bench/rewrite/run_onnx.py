"""Bake-off runner for 4-bit ONNX text models on the processor.

    python run_onnx.py <name> <model-dir> <reports-dir> [--threads 8] [--limit N]

Greedy decoding, shared prompt start cached per mode (as Aural does). Writes
<date>_<time>_<name>.json with every output, timings and peak memory.
"""
import argparse
import datetime
import json
import os
import re
import time

import numpy as np
import onnxruntime as ort
import psutil
from jinja2.sandbox import ImmutableSandboxedEnvironment
from tokenizers import Tokenizer

import cases


def raise_exception(message):
    raise ValueError(message)


def load_json(path):
    if not os.path.exists(path):
        return {}
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def session(path, threads):
    o = ort.SessionOptions()
    o.intra_op_num_threads = threads
    return ort.InferenceSession(path, o, providers=["CPUExecutionProvider"])


class Model:
    def __init__(self, d, threads):
        self.tok = Tokenizer.from_file(f"{d}/tokenizer.json")
        tc = load_json(f"{d}/tokenizer_config.json")
        template = tc.get("chat_template")
        if os.path.exists(f"{d}/chat_template.jinja"):
            with open(f"{d}/chat_template.jinja", encoding="utf-8") as f:
                template = f.read()
        env = ImmutableSandboxedEnvironment(trim_blocks=True, lstrip_blocks=True)
        env.filters["tojson"] = lambda v, **k: json.dumps(v)
        env.globals["raise_exception"] = raise_exception
        env.globals["strftime_now"] = lambda f: datetime.datetime.now().strftime(f)
        # Training-only markers that plain Jinja does not know.
        template = re.sub(r"\{%-?\s*(end)?generation\s*-?%\}", "", template)
        self.template = env.from_string(template)
        self.bos = tc.get("bos_token") or ""

        onnx = f"{d}/onnx" if os.path.isdir(f"{d}/onnx") else d
        split = os.path.exists(f"{onnx}/embed_tokens_q4.onnx")
        self.embed = session(f"{onnx}/embed_tokens_q4.onnx", threads) if split else None
        main = f"{onnx}/decoder_model_merged_q4.onnx" if split else f"{onnx}/model_q4.onnx"
        self.model = session(main, threads)
        self.inputs = {i.name: i for i in self.model.get_inputs()}
        self.outputs = [o.name for o in self.model.get_outputs()]

        eos = load_json(f"{d}/generation_config.json").get("eos_token_id")
        eos = eos if isinstance(eos, list) else [eos]
        for t in ("<|im_end|>", "<|endoftext|>", "<turn|>"):
            ids = self.tok.encode(t, add_special_tokens=False).ids
            eos.append(ids[0] if len(ids) == 1 else None)
        self.stop = {e for e in eos if e is not None}

    def prompt(self, mode, text):
        if mode == "grammar":
            return self.encode(
                [{"role": "system", "content": cases.GRAMMAR}, {"role": "user", "content": text}]
            )
        messages = [{"role": "system", "content": cases.system(mode)}]
        messages += [
            {"role": "user", "content": cases.wrap(cases.EXAMPLE_IN)},
            {"role": "assistant", "content": cases.EXAMPLES[mode]},
            {"role": "user", "content": cases.wrap(text)},
        ]
        return self.encode(messages)

    def encode(self, messages):
        s = self.template.render(
            messages=messages,
            add_generation_prompt=True,
            enable_thinking=False,
            bos_token=self.bos,
        )
        return self.tok.encode(s, add_special_tokens=False).ids

    def empty_cache(self):
        cache = {}
        for name, i in self.inputs.items():
            if name.startswith("past"):
                shape = [
                    d if isinstance(d, int) else (0 if "sequence" in str(d) else 1)
                    for d in i.shape
                ]
                dtype = np.float16 if "float16" in i.type else np.float32
                cache[name] = np.zeros(shape, dtype=dtype)
        return cache

    def step(self, ids, past_len, cache):
        x = np.array([ids], dtype=np.int64)
        total = past_len + len(ids)
        feed = dict(cache)
        if self.embed:
            names = [o.name for o in self.embed.get_outputs()]
            feed.update(zip(names, self.embed.run(names, {"input_ids": x})))
        else:
            feed["input_ids"] = x
        feed["attention_mask"] = np.ones((1, total), dtype=np.int64)
        if "position_ids" in self.inputs:
            feed["position_ids"] = np.arange(past_len, total, dtype=np.int64)[None]
        for name in ("num_logits_to_keep", "logits_to_keep"):
            if name in self.inputs:
                scalar = not self.inputs[name].shape
                feed[name] = np.array(1 if scalar else [1], dtype=np.int64)
        out = dict(zip(self.outputs, self.model.run(self.outputs, feed)))
        new = {}
        for name, value in out.items():
            if name.startswith("present_conv"):
                new[name.replace("present_conv", "past_conv")] = value
            elif name.startswith("present"):
                new[name.replace("present", "past_key_values")] = value
        missing = set(cache) - set(new)
        assert not missing, f"cache outputs not mapped: {sorted(missing)[:3]}"
        return int(out["logits"][0, -1].argmax()), new


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("name")
    ap.add_argument("dir")
    ap.add_argument("reports")
    ap.add_argument("--threads", type=int, default=8)
    ap.add_argument("--grammar", action="store_true", help="grammar-only model")
    ap.add_argument("--mode", help="run only this mode")
    ap.add_argument("--limit", type=int, default=len(cases.CASES))
    a = ap.parse_args()
    proc = psutil.Process()
    stamp = datetime.datetime.now().strftime("%Y-%m-%d_%H%M")
    t = time.perf_counter()
    m = Model(a.dir, a.threads)
    result = {"model": a.name, "threads": a.threads, "load_s": time.perf_counter() - t, "modes": {}}
    for mode in [a.mode] if a.mode else (["grammar"] if a.grammar else cases.STYLES):
        prompts = [m.prompt(mode, c[0]) for c in cases.CASES[: a.limit]]
        shared = len(os.path.commonprefix([m.prompt(mode, "a"), m.prompt(mode, "Zebra")]))
        shared = min([shared] + [len(p) - 1 for p in prompts])
        t = time.perf_counter()
        _, prefix = m.step(prompts[0][:shared], 0, m.empty_cache())
        warm = time.perf_counter() - t
        rows = []
        for case, ids in zip(cases.CASES, prompts):
            assert ids[:shared] == prompts[0][:shared]
            t = time.perf_counter()
            cache, past, todo, out, finished = prefix, shared, ids[shared:], [], False
            for _ in range(min(len(case[0].split()) * 3 + 32, 256)):
                token, cache = m.step(todo, past, cache)
                past += len(todo)
                if token in m.stop:
                    finished = True
                    break
                out.append(token)
                todo = [token]
            text = cases.clean(m.tok.decode(out))
            found = cases.problems(case, mode, text) + ([] if finished else ["cut off"])
            rows.append({"in": case[0], "out": text, "s": time.perf_counter() - t, "problems": found})
            print(f"[{mode}] {rows[-1]['s']:.1f}s {found or ''} {text}", flush=True)
        result["modes"][mode] = {"prefix_tokens": shared, "prefix_s": warm, "rows": rows}
    info = proc.memory_info()
    result["peak_mb"] = getattr(info, "peak_wset", info.rss) / 1e6
    path = os.path.join(a.reports, f"{stamp}_{a.name}{'_' + a.mode if a.mode else ''}.json")
    with open(path, "w", encoding="utf-8") as f:
        json.dump(result, f, indent=1, ensure_ascii=False)
    for mode, r in result["modes"].items():
        times = sorted(x["s"] for x in r["rows"])
        clean = sum(not x["problems"] for x in r["rows"])
        print(f"{mode}: {clean}/{len(times)} clean, median {times[len(times) // 2]:.1f}s, max {times[-1]:.1f}s")
    print(f"load {result['load_s']:.1f}s, peak {result['peak_mb']:.0f} MB -> {path}")


if __name__ == "__main__":
    main()
