export const RECOMMENDED_CONTEXT_SIZE = 8192;
export const MIN_CONTEXT_SIZE = 512;
export const MAX_CONTEXT_SIZE = 1_048_576;
const STORAGE_KEY = "rust-chat.context-settings";

export type ContextMode = "model_max" | "custom";
export type ContextSettings = { mode: ContextMode; customSize: number };

export const DEFAULT_CONTEXT_SETTINGS: ContextSettings = {
  mode: "custom",
  customSize: RECOMMENDED_CONTEXT_SIZE,
};

export function readContextSettings(storage: Pick<Storage, "getItem">): ContextSettings {
  try {
    const value = JSON.parse(storage.getItem(STORAGE_KEY) ?? "null") as {
      mode?: string;
      customSize?: unknown;
    };
    if (
      (value.mode === "recommended" || value.mode === "model_max" || value.mode === "custom") &&
      validCustomSize(value.customSize)
    ) {
      return {
        mode: value.mode === "recommended" ? "custom" : value.mode,
        customSize: value.customSize,
      };
    }
  } catch {
    // 壊れたlocal settingは安全な既定値へ戻す。
  }
  return DEFAULT_CONTEXT_SETTINGS;
}

export function writeContextSettings(
  storage: Pick<Storage, "setItem">,
  settings: ContextSettings,
): void {
  storage.setItem(STORAGE_KEY, JSON.stringify(settings));
}

export function validCustomSize(value: unknown): value is number {
  return (
    typeof value === "number" &&
    Number.isInteger(value) &&
    value >= MIN_CONTEXT_SIZE &&
    value <= MAX_CONTEXT_SIZE
  );
}

export function contextSizeForLoad(settings: ContextSettings): number {
  if (settings.mode === "model_max") return 0;
  return settings.customSize;
}

export function effectiveContextSize(
  settings: ContextSettings,
  modelMaximum: number | null,
): number | null {
  const requested = contextSizeForLoad(settings);
  return requested === 0 ? modelMaximum : requested;
}
