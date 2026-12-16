import { describe, expect, it } from "vitest";
import { accuracyText, progress, recommendationCard, remainingSeconds, stageIndex, STAGES, waitText, type CardInput } from "./hwcard";
import type { Label, ModelStatus, VariantResult } from "./types";

function model(id: string, name: string, mb: number, state: ModelStatus["state"] = { kind: "available" }): ModelStatus {
  return {
    id,
    name,
    engine: "parakeet",
    description: "",
    size_bytes: mb * 1_000_000,
    min_ram_mb: 1000,
    state,
    removable: false,
    compatible: true,
    recommended: false,
    license_id: "CC-BY-4.0",
    attribution: "",
    variants: [`${id}@cpu`],
    runtime: "onnx",
    precision: "int8",
    retired: false,
  };
}

function result(variant: string, wer: number, p50: number, measured = true): VariantResult {
  return {
    variant,
    metrics: { wer, words: 400, p50_ms: p50, p95_ms: p50 * 2, rtf: 0.1 },
    load_ms: 1000,
    ram_mb: 900,
    vram_mb: null,
    spread: 0,
    passes: 3,
    stability: { state: "stable" },
    measured,
    error: null,
  };
}

const L = (...names: Label["label"][]): Label[] => names.map((label) => ({ label }) as Label);

function input(over: Partial<CardInput> = {}): CardInput {
  return {
    models: [model("parakeet", "Parakeet v2", 660), model("turbo", "Whisper turbo", 574), model("moon", "Moonshine Streaming", 250)],
    results: [result("parakeet@cpu", 0.025, 280), result("turbo@vulkan", 0.024, 295), result("moon@cpu", 0.05, 150)],
    labels: {
      "parakeet@cpu": L("recommended"),
      "turbo@vulkan": L("most_accurate"),
      "moon@cpu": L("fastest", "live_text"),
    },
    activeVariant: null,
    ...over,
  };
}

describe("recommendationCard", () => {
  it("leads with the recommended variant and everything needed to decide", () => {
    const card = recommendationCard(input())!;
    expect(card.main.variant).toBe("parakeet@cpu");
    expect(card.main.name).toBe("Parakeet v2");
    expect(card.main.why).toBe("Fast and accurate on your processor");
    expect(card.main.waitMs).toBe(280);
    expect(card.main.sizeMb).toBe(660);
    expect(card.main.action).toBe("download");
  });

  it("lists the other good options, each with its own action, best first", () => {
    const card = recommendationCard(input())!;
    expect(card.others.map((o) => o.variant)).toEqual(["turbo@vulkan", "moon@cpu"]);
    expect(card.others[0]!.why).toBe("Most accurate, on your graphics card");
    expect(card.others[1]!.why).toBe("Shows words while you speak");
  });

  it("offers Use for an installed model and nothing for the one in use", () => {
    const models = input().models.map((m) => (m.id === "parakeet" ? { ...m, state: { kind: "installed" } as const } : m));
    expect(recommendationCard(input({ models }))!.main.action).toBe("use");
    expect(recommendationCard(input({ models, activeVariant: "parakeet@cpu" }))!.main.action).toBe("in_use");
  });

  it("shows download progress inside the card", () => {
    const models = input().models.map((m) =>
      m.id === "parakeet" ? { ...m, state: { kind: "downloading", downloaded: 330, total: 660 } as const } : m,
    );
    const card = recommendationCard(input({ models }))!;
    expect(card.main.action).toBe("downloading");
    expect(card.main.progress).toBeCloseTo(0.5);
  });

  it("never recommends a model with a wait over 1.5 seconds", () => {
    const results = [result("parakeet@cpu", 0.025, 1600)];
    const labels = { "parakeet@cpu": L("recommended") };
    expect(recommendationCard(input({ results, labels }))).toBeNull();
  });

  it("leaves out options over 1.5 seconds and ones that won't work well", () => {
    const results = [...input().results.slice(0, 1), result("turbo@vulkan", 0.024, 2100)];
    const labels: Record<string, Label[]> = {
      "parakeet@cpu": L("recommended"),
      "turbo@vulkan": L("most_accurate"),
      "moon@cpu": [{ label: "wont_work_well", reason: { kind: "too_slow" } }],
    };
    expect(recommendationCard(input({ results, labels }))!.others).toEqual([]);
  });

  it("is null before the PC was checked", () => {
    expect(recommendationCard(input({ labels: {}, results: [] }))).toBeNull();
  });
});

describe("plain words", () => {
  it("says the wait in seconds", () => {
    expect(waitText(280)).toBe("About 0.3 s after you stop talking");
    expect(waitText(40)).toBe("Almost instant after you stop talking");
    expect(waitText(1240)).toBe("About 1.2 s after you stop talking");
  });

  it("says accuracy as mistakes per words", () => {
    expect(accuracyText(0.025)).toBe("Very accurate: about 1 mistake in 40 words");
    expect(accuracyText(0.05)).toBe("Accurate: about 1 mistake in 20 words");
    expect(accuracyText(0.1)).toBe("Fair: about 1 mistake in 10 words");
    expect(accuracyText(0)).toBe("Very accurate: no mistakes in the test");
  });
});

describe("test progress", () => {
  it("maps each check step to one of the five stages", () => {
    expect(stageIndex({ step: "detecting" })).toBe(0);
    expect(stageIndex({ step: "downloading_probes" })).toBe(1);
    expect(stageIndex({ step: "calibrating", backend: "cpu" })).toBe(2);
    expect(stageIndex({ step: "measuring", variant: "parakeet@cpu" })).toBe(2);
    expect(stageIndex({ step: "calibrating", backend: "vulkan" })).toBe(3);
    expect(stageIndex({ step: "measuring", variant: "turbo@directml" })).toBe(3);
    expect(stageIndex({ step: "estimating" })).toBe(4);
    expect(stageIndex(null)).toBe(0);
    expect(STAGES).toHaveLength(5);
  });

  it("estimates the time left from progress so far, only once there is some", () => {
    expect(remainingSeconds(0, 10)).toBeNull();
    expect(remainingSeconds(0.5, 30)).toBe(30);
    expect(remainingSeconds(0.25, 30)).toBe(90);
    expect(remainingSeconds(1, 30)).toBe(0);
  });

  it("reports overall progress from finished measurements, else from the stage", () => {
    expect(progress({ step: { step: "detecting" }, done: 0, total: 0 })).toBe(0);
    expect(progress({ step: { step: "estimating" }, done: 0, total: 0 })).toBeCloseTo(0.8);
    expect(progress({ step: { step: "measuring", variant: "a@cpu" }, done: 3, total: 6 })).toBeCloseTo(0.5);
  });
});
