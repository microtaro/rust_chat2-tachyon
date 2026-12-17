import { describe, expect, it, vi } from "vitest";

import {
  presetSettings,
  readInferenceSettings,
  reasoningBudgetOption,
  reasoningBudgetValue,
  recommendedThreads,
  validInferenceSettings,
  writeInferenceSettings,
} from "../inference-settings";

describe("inference settings", () => {
  it("GemmaとQwenの代表値をCPU推奨threadと組み合わせる", () => {
    expect(presetSettings("gemma4", 8)).toMatchObject({
      temperature: 1,
      topP: 0.95,
      topK: 64,
      repeatPenalty: 1,
      threads: 8,
      reasoningBudget: -1,
      specDraftMax: 3,
      specDraftMin: 0,
      specDraftSplitProbability: 0.1,
      specDraftMinProbability: 0,
    });
    expect(presetSettings("qwen35", 8)).toMatchObject({
      temperature: 0.7,
      topP: 0.8,
      topK: 20,
      repeatPenalty: 1.05,
    });
  });

  it("SMTを仮定できる偶数threadでは半数を推奨する", () => {
    expect(recommendedThreads(16)).toBe(8);
    expect(recommendedThreads(6)).toBe(3);
    expect(recommendedThreads(1)).toBe(1);
  });

  it("保存値を検証し、壊れていれば推奨値へ戻す", () => {
    const setItem = vi.fn();
    const settings = presetSettings("gemma4", 8);
    writeInferenceSettings({ setItem }, settings);
    expect(setItem).toHaveBeenCalled();
    expect(readInferenceSettings({ getItem: () => JSON.stringify(settings) }, 4)).toEqual(settings);
    expect(readInferenceSettings({ getItem: () => '{"threads":0}' }, 4).threads).toBe(4);
    expect(validInferenceSettings({ ...settings, topP: 2 })).toBe(false);
    expect(validInferenceSettings({ ...settings, specDraftMin: 4 })).toBe(false);
    expect(
      readInferenceSettings(
        { getItem: () => JSON.stringify({ ...settings, specDraftMax: undefined }) },
        4,
      ).specDraftMax,
    ).toBe(3);
  });

  it("思考予算の内部値を利用者向け選択肢へ変換する", () => {
    expect(reasoningBudgetOption(-1)).toBe("model_default");
    expect(reasoningBudgetOption(1024)).toBe("1024");
    expect(reasoningBudgetOption(777)).toBe("custom");
    expect(reasoningBudgetValue("model_default")).toBe(-1);
    expect(reasoningBudgetValue("2048")).toBe(2048);
  });
});
