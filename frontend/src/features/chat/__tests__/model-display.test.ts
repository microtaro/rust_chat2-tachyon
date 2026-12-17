import { describe, expect, it } from "vitest";

import {
  formatContextSize,
  formatModelSize,
  loadProgressPercent,
  loadStageLabel,
  mtpModeLabel,
  visionLabel,
} from "../model-display";

describe("model display", () => {
  it("model sizeを読みやすく表示する", () => {
    expect(formatModelSize(4.8 * 1024 ** 3)).toBe("4.8 GB");
    expect(formatModelSize(96 * 1024 ** 2)).toBe("96 MB");
  });

  it("llama.cppの各ロード段階を全体進捗へ変換する", () => {
    const stages = ["text_model", "spec_model", "mmproj_model"];
    expect(loadProgressPercent(stages, "text_model", 0.5)).toBeCloseTo(16.67, 1);
    expect(loadProgressPercent(stages, "spec_model", 0.5)).toBe(50);
    expect(loadProgressPercent(stages, "mmproj_model", 1)).toBe(100);
    expect(loadProgressPercent([], null, 0)).toBe(0);
  });

  it("llama.cppのロード段階を日本語表示する", () => {
    expect(loadStageLabel("text_model")).toBe("モデル本体を読み込み中");
    expect(loadStageLabel("spec_model")).toBe("MTPモデルを読み込み中");
    expect(loadStageLabel("mmproj_model")).toBe("画像モデルを読み込み中");
  });

  it("MTP方式を区別する", () => {
    expect(mtpModeLabel("companion")).toBe("MTP外付け");
    expect(mtpModeLabel("embedded")).toBe("MTP内蔵");
    expect(mtpModeLabel(null)).toBe("通常");
  });

  it("画像対応モデルを目印付きで表示する", () => {
    expect(visionLabel(true)).toBe("◉ 画像対応");
    expect(visionLabel(false)).toBe("テキスト");
  });

  it("context sizeをK単位で表示する", () => {
    expect(formatContextSize(8192)).toBe("8K");
    expect(formatContextSize(131_072)).toBe("128K");
    expect(formatContextSize(null)).toBe("不明");
  });
});
