import { describe, expect, it, vi } from "vitest";

import {
  DEFAULT_CONTEXT_SETTINGS,
  contextSizeForLoad,
  effectiveContextSize,
  readContextSettings,
  writeContextSettings,
} from "../context-settings";

describe("context settings", () => {
  it("未設定時は推奨8Kを使う", () => {
    expect(readContextSettings({ getItem: () => null })).toEqual(DEFAULT_CONTEXT_SETTINGS);
    expect(contextSizeForLoad(DEFAULT_CONTEXT_SETTINGS)).toBe(8192);
  });

  it("model maximumと任意値を区別する", () => {
    expect(contextSizeForLoad({ mode: "model_max", customSize: 8192 })).toBe(0);
    expect(effectiveContextSize({ mode: "model_max", customSize: 8192 }, 131_072)).toBe(131_072);
    expect(contextSizeForLoad({ mode: "custom", customSize: 16_384 })).toBe(16_384);
  });

  it("保存値を読み戻し、不正値は既定へ戻す", () => {
    const setItem = vi.fn();
    const settings = { mode: "custom" as const, customSize: 32_768 };
    writeContextSettings({ setItem }, settings);
    expect(setItem).toHaveBeenCalledWith("rust-chat.context-settings", JSON.stringify(settings));
    expect(readContextSettings({ getItem: () => JSON.stringify(settings) })).toEqual(settings);
    expect(readContextSettings({ getItem: () => '{"mode":"custom","customSize":1}' })).toEqual(
      DEFAULT_CONTEXT_SETTINGS,
    );
  });

  it("旧推奨値設定を固定値へ移行する", () => {
    expect(
      readContextSettings({
        getItem: () => JSON.stringify({ mode: "recommended", customSize: 8192 }),
      }),
    ).toEqual({ mode: "custom", customSize: 8192 });
  });
});
