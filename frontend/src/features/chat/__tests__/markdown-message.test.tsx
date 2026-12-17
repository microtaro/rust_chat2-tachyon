import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { MarkdownMessage } from "../MarkdownMessage";

describe("MarkdownMessage", () => {
  it("GFMの表とコードブロックをHTMLへ変換する", () => {
    const html = renderToStaticMarkup(
      <MarkdownMessage
        content={"| 名前 | 値 |\n| --- | --- |\n| context | 8192 |\n\n```sql\nSELECT 1;\n```"}
      />,
    );

    expect(html).toContain("<table>");
    expect(html).toContain('<code class="language-sql">SELECT 1;');
  });

  it("生HTMLを実行可能な要素として描画しない", () => {
    const html = renderToStaticMarkup(<MarkdownMessage content={'<script>alert("x")</script>'} />);

    expect(html).not.toContain("<script>");
    expect(html).toContain("&lt;script&gt;");
  });
});
