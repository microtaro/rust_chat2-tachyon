const STORAGE_KEY = "rust-chat.inference-settings";

export type ModelPreset = "gemma4" | "qwen35" | "custom";

export type InferenceSettings = {
  preset: ModelPreset;
  temperature: number;
  topP: number;
  topK: number;
  repeatPenalty: number;
  threads: number;
  reasoningBudget: number;
  specDraftMax: number;
  specDraftMin: number;
  specDraftSplitProbability: number;
  specDraftMinProbability: number;
};

export type ReasoningBudgetOption =
  | "model_default"
  | "0"
  | "512"
  | "1024"
  | "2048"
  | "4096"
  | "custom";

const PRESETS: Record<Exclude<ModelPreset, "custom">, Omit<InferenceSettings, "threads">> = {
  gemma4: {
    preset: "gemma4",
    temperature: 1,
    topP: 0.95,
    topK: 64,
    repeatPenalty: 1,
    reasoningBudget: -1,
    specDraftMax: 3,
    specDraftMin: 0,
    specDraftSplitProbability: 0.1,
    specDraftMinProbability: 0,
  },
  qwen35: {
    preset: "qwen35",
    temperature: 0.7,
    topP: 0.8,
    topK: 20,
    repeatPenalty: 1.05,
    reasoningBudget: -1,
    specDraftMax: 3,
    specDraftMin: 0,
    specDraftSplitProbability: 0.1,
    specDraftMinProbability: 0,
  },
};

export function presetSettings(
  preset: Exclude<ModelPreset, "custom">,
  threads: number,
): InferenceSettings {
  return { ...PRESETS[preset], threads };
}

export function recommendedThreads(logicalThreads: number): number {
  if (!Number.isInteger(logicalThreads) || logicalThreads < 1) return 1;
  return logicalThreads >= 4 && logicalThreads % 2 === 0 ? logicalThreads / 2 : logicalThreads;
}

export function readInferenceSettings(
  storage: Pick<Storage, "getItem">,
  recommended: number,
): InferenceSettings {
  try {
    const stored = JSON.parse(storage.getItem(STORAGE_KEY) ?? "null") as Partial<InferenceSettings>;
    const base = presetSettings(stored?.preset === "qwen35" ? "qwen35" : "gemma4", recommended);
    const value = { ...base, ...stored } as InferenceSettings;
    if (validInferenceSettings(value)) return value;
  } catch {
    // 壊れたlocal settingは現在のCPU推奨値へ戻す。
  }
  return presetSettings("gemma4", recommended);
}

export function writeInferenceSettings(
  storage: Pick<Storage, "setItem">,
  settings: InferenceSettings,
): void {
  storage.setItem(STORAGE_KEY, JSON.stringify(settings));
}

export function validInferenceSettings(value: unknown): value is InferenceSettings {
  if (typeof value !== "object" || value === null) return false;
  const settings = value as Partial<InferenceSettings>;
  return (
    ["gemma4", "qwen35", "custom"].includes(settings.preset ?? "") &&
    typeof settings.temperature === "number" &&
    settings.temperature >= 0 &&
    settings.temperature <= 2 &&
    typeof settings.topP === "number" &&
    settings.topP >= 0 &&
    settings.topP <= 1 &&
    Number.isInteger(settings.topK) &&
    (settings.topK ?? -1) >= 0 &&
    (settings.topK ?? 1001) <= 1000 &&
    typeof settings.repeatPenalty === "number" &&
    settings.repeatPenalty >= 0.5 &&
    settings.repeatPenalty <= 2 &&
    Number.isInteger(settings.threads) &&
    (settings.threads ?? 0) >= 1 &&
    (settings.threads ?? 513) <= 512 &&
    Number.isInteger(settings.reasoningBudget) &&
    (settings.reasoningBudget ?? -2) >= -1 &&
    (settings.reasoningBudget ?? 1_048_577) <= 1_048_576 &&
    Number.isInteger(settings.specDraftMax) &&
    (settings.specDraftMax ?? -1) >= 0 &&
    (settings.specDraftMax ?? 1025) <= 1024 &&
    Number.isInteger(settings.specDraftMin) &&
    (settings.specDraftMin ?? -1) >= 0 &&
    (settings.specDraftMin ?? 1025) <= (settings.specDraftMax ?? -1) &&
    typeof settings.specDraftSplitProbability === "number" &&
    settings.specDraftSplitProbability >= 0 &&
    settings.specDraftSplitProbability <= 1 &&
    typeof settings.specDraftMinProbability === "number" &&
    settings.specDraftMinProbability >= 0 &&
    settings.specDraftMinProbability <= 1
  );
}

export function markCustom(settings: InferenceSettings): InferenceSettings {
  return { ...settings, preset: "custom" };
}

export function reasoningBudgetOption(budget: number): ReasoningBudgetOption {
  if (budget === -1) return "model_default";
  if ([0, 512, 1024, 2048, 4096].includes(budget)) return String(budget) as ReasoningBudgetOption;
  return "custom";
}

export function reasoningBudgetValue(option: Exclude<ReasoningBudgetOption, "custom">): number {
  return option === "model_default" ? -1 : Number(option);
}
