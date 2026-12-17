import { describe, expect, it } from "vitest";

import { MAX_IMAGE_BYTES, validateImage } from "../image-upload";

describe("image upload", () => {
  it("対応画像を受け付ける", () => {
    expect(validateImage(new File(["image"], "sample.png", { type: "image/png" }))).toBeNull();
  });

  it("未対応形式と8MB超過を拒否する", () => {
    expect(validateImage(new File(["text"], "sample.txt", { type: "text/plain" }))).toContain(
      "PNG",
    );
    expect(
      validateImage(
        new File([new Uint8Array(MAX_IMAGE_BYTES + 1)], "large.png", { type: "image/png" }),
      ),
    ).toContain("8MB");
  });
});
