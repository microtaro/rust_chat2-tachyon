export function formatModelSize(sizeBytes: number): string {
  const gib = sizeBytes / 1024 ** 3;
  if (gib >= 1) return `${gib.toFixed(1)} GB`;
  return `${Math.max(1, Math.round(sizeBytes / 1024 ** 2))} MB`;
}

export function loadProgressPercent(
  stages: string[],
  current: string | null,
  value: number,
): number {
  if (stages.length === 0 || current === null) return 0;
  const stageIndex = stages.indexOf(current);
  if (stageIndex < 0) return 0;
  const stageProgress = Math.min(1, Math.max(0, value));
  return Math.min(100, Math.max(0, ((stageIndex + stageProgress) / stages.length) * 100));
}

export function loadStageLabel(stage: string | null): string {
  if (stage === "text_model") return "モデル本体を読み込み中";
  if (stage === "spec_model") return "MTPモデルを読み込み中";
  if (stage === "mmproj_model") return "画像モデルを読み込み中";
  if (stage === "ready") return "起動完了";
  return "モデルを準備中";
}

export function mtpModeLabel(mode: "companion" | "embedded" | null): string {
  if (mode === "companion") return "MTP外付け";
  if (mode === "embedded") return "MTP内蔵";
  return "通常";
}

export function visionLabel(supportsVision: boolean): string {
  return supportsVision ? "◉ 画像対応" : "テキスト";
}

export function formatContextSize(contextSize: number | null): string {
  if (contextSize === null) return "不明";
  if (contextSize >= 1024 && contextSize % 1024 === 0) return `${contextSize / 1024}K`;
  return contextSize.toLocaleString("ja-JP");
}
