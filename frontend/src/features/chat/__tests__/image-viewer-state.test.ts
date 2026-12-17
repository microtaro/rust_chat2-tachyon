import { describe, expect, it } from "vitest";

import { clampImageZoom, nextImageZoom } from "../image-viewer-state";

describe("image viewer zoom", () => {
  it("拡大率を50%から500%に制限する", () => {
    expect(clampImageZoom(0.1)).toBe(0.5);
    expect(clampImageZoom(8)).toBe(5);
  });

  it("段階的に拡大縮小する", () => {
    expect(nextImageZoom(1, "in")).toBe(1.2);
    expect(nextImageZoom(1.2, "out")).toBe(1);
  });
});
