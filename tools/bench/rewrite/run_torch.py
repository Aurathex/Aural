"""Bake-off runner for models without a ready ONNX export (quality only, not speed).

    python run_torch.py coedit|grmr <model-dir> <reports-dir>
"""
import datetime
import json
import os
import sys
import time

import torch
from transformers import AutoModelForCausalLM, AutoModelForSeq2SeqLM, AutoTokenizer

import cases

COEDIT = {
    "casual": "Fix grammatical errors in this sentence: ",
    "formal": "Write this more formally: ",
    "concise": "Make this text more concise: ",
}


def main():
    kind, d, reports = sys.argv[1:4]
    torch.set_num_threads(6)
    stamp = datetime.datetime.now().strftime("%Y-%m-%d_%H%M")
    tok = AutoTokenizer.from_pretrained(d)
    cls = AutoModelForSeq2SeqLM if kind == "coedit" else AutoModelForCausalLM
    model = cls.from_pretrained(d, dtype=torch.float32).eval()
    result = {"model": kind, "runtime": "PyTorch float32 (quality only)", "modes": {}}
    for mode in COEDIT if kind == "coedit" else ["grammar"]:
        rows = []
        for case in cases.CASES:
            if kind == "coedit":
                x = tok(COEDIT[mode] + case[0], return_tensors="pt")
            else:
                x = tok.apply_chat_template(
                    [{"role": "user", "content": case[0]}],
                    add_generation_prompt=True,
                    return_tensors="pt",
                    return_dict=True,
                )
            t = time.perf_counter()
            with torch.inference_mode():
                y = model.generate(**x, max_new_tokens=128, do_sample=False)
            new = y[0] if kind == "coedit" else y[0][x["input_ids"].shape[1] :]
            out = cases.clean(tok.decode(new, skip_special_tokens=True))
            found = cases.problems(case, mode, out)
            rows.append({"in": case[0], "out": out, "s": time.perf_counter() - t, "problems": found})
            print(f"[{mode}] {found or ''} {out}", flush=True)
        result["modes"][mode] = {"rows": rows}
    path = os.path.join(reports, f"{stamp}_{kind}.json")
    with open(path, "w", encoding="utf-8") as f:
        json.dump(result, f, indent=1, ensure_ascii=False)
    print("->", path)


if __name__ == "__main__":
    main()
