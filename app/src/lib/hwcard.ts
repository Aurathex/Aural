// The Test My PC result: one recommended model with everything needed to decide, and
// the other good options. Pure, so the rules are unit-tested.
import type { HwStep, HwTestStatus, Label, ModelStatus, VariantResult } from "./types";

/** Never suggest a model that makes you wait longer than this after you stop talking. */
export const MAX_WAIT_MS = 1500;

export interface CardInput {
  models: ModelStatus[];
  results: VariantResult[];
  labels: Record<string, Label[]>;
  activeVariant: string | null;
}

export type CardAction = "download" | "downloading" | "use" | "in_use";

export interface CardOption {
  variant: string;
  modelId: string;
  name: string;
  /** One line: why this one. */
  why: string;
  waitMs: number;
  wer: number;
  sizeMb: number;
  measured: boolean;
  action: CardAction;
  /** 0–1 while downloading. */
  progress: number;
}

export interface Card {
  main: CardOption;
  others: CardOption[];
}

const has = (ls: Label[] | undefined, l: Label["label"]) => !!ls?.some((x) => x.label === l);
const onGpu = (variant: string) => (variant.split("@")[1] ?? "cpu") !== "cpu";
const where = (variant: string) => (onGpu(variant) ? "your graphics card" : "your processor");

function why(variant: string, ls: Label[], main: boolean): string {
  if (main) return `Fast and accurate on ${where(variant)}`;
  if (has(ls, "live_text")) return "Shows words while you speak";
  if (has(ls, "most_accurate")) return `Most accurate, on ${where(variant)}`;
  if (has(ls, "fastest")) return `Fastest, on ${where(variant)}`;
  return `Also good on ${where(variant)}`;
}

function option(variant: string, input: CardInput, main: boolean): CardOption | null {
  const modelId = variant.split("@")[0] ?? variant;
  const m = input.models.find((x) => x.id === modelId);
  const r = input.results.find((x) => x.variant === variant);
  const ls = input.labels[variant] ?? [];
  if (!m || !r?.metrics || has(ls, "wont_work_well") || r.metrics.p50_ms > MAX_WAIT_MS) return null;
  let action: CardAction = "download";
  let progress = 0;
  if (input.activeVariant === variant) action = "in_use";
  else if (m.state.kind === "downloading") {
    action = "downloading";
    progress = m.state.total > 0 ? m.state.downloaded / m.state.total : 0;
  } else if (m.state.kind === "installed" || m.state.kind === "active") action = "use";
  return {
    variant,
    modelId,
    name: m.name,
    why: why(variant, ls, main),
    waitMs: r.metrics.p50_ms,
    wer: r.metrics.wer,
    sizeMb: Math.round(m.size_bytes / 1_000_000),
    measured: r.measured,
    action,
    progress,
  };
}

const rank = (ls: Label[]) => (has(ls, "most_accurate") ? 0 : has(ls, "fastest") ? 1 : has(ls, "live_text") ? 2 : 3);

export function recommendationCard(input: CardInput): Card | null {
  const rec = Object.entries(input.labels).find(([, ls]) => has(ls, "recommended"))?.[0];
  const main = rec ? option(rec, input, true) : null;
  if (!main) return null;
  const others = Object.entries(input.labels)
    .filter(([v, ls]) => v !== rec && (has(ls, "most_accurate") || has(ls, "fastest") || has(ls, "live_text")))
    .sort(([, a], [, b]) => rank(a) - rank(b))
    .map(([v]) => option(v, input, false))
    .filter((o): o is CardOption => o !== null);
  return { main, others };
}

export function waitText(ms: number): string {
  if (ms < 100) return "Almost instant after you stop talking";
  return `About ${(ms / 1000).toFixed(1)} s after you stop talking`;
}

export function accuracyText(wer: number): string {
  if (wer <= 0) return "Very accurate: no mistakes in the test";
  const n = Math.round(1 / wer);
  const word = wer <= 0.03 ? "Very accurate" : wer <= 0.06 ? "Accurate" : "Fair";
  return `${word}: about 1 mistake in ${n} words`;
}

/** The stages the check shows while it runs. */
export const STAGES = [
  "Checking hardware",
  "Downloading test models",
  "Measuring processor",
  "Measuring graphics card",
  "Choosing",
] as const;

export function stageIndex(step: HwStep | null): number {
  switch (step?.step) {
    case "downloading_probes":
      return 1;
    case "calibrating":
      return step.backend === "cpu" ? 2 : 3;
    case "measuring":
      return onGpu(step.variant) ? 3 : 2;
    case "estimating":
    case "done":
      return 4;
    default:
      return 0;
  }
}

/** 0–1: finished measurements when known, else how far through the stages. */
export function progress(s: Pick<HwTestStatus, "step" | "done" | "total">): number {
  if (s.total > 0) return Math.min(1, s.done / s.total);
  return stageIndex(s.step) / STAGES.length;
}

/** Seconds left, extrapolated from the time taken so far; null until there is progress. */
export function remainingSeconds(fraction: number, elapsedSeconds: number): number | null {
  if (fraction <= 0) return null;
  return Math.max(0, Math.round((elapsedSeconds / fraction) * (1 - fraction)));
}
