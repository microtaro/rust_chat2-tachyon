import { describe, expect, it } from "vitest";
import { chatReducer, initialChatState } from "../chat-state";

describe("chatReducer", () => {
  it("user送信後にassistant応答を順に追加する", () => {
    const pending = chatReducer(initialChatState, {
      type: "send-started",
      message: { id: "user-1", role: "user", content: "hello" },
    });
    expect(pending.pending).toBe(true);
    expect(pending.messages).toEqual([{ id: "user-1", role: "user", content: "hello" }]);

    const complete = chatReducer(pending, {
      type: "send-succeeded",
      message: { id: "assistant-1", role: "assistant", content: "Hello from Gemma" },
    });
    expect(complete.pending).toBe(false);
    expect(complete.messages.map((message) => message.role)).toEqual(["user", "assistant"]);
  });

  it("失敗時もuser messageを残してpendingを解除する", () => {
    const pending = chatReducer(initialChatState, {
      type: "send-started",
      message: { id: "user-1", role: "user", content: "hello" },
    });
    const recovered = chatReducer(pending, { type: "send-failed" });
    expect(recovered.pending).toBe(false);
    expect(recovered.messages).toHaveLength(1);
  });

  it("履歴をクリアする", () => {
    const state = {
      messages: [{ id: "user-1", role: "user" as const, content: "hello" }],
      pending: false,
    };
    expect(chatReducer(state, { type: "clear" })).toEqual(initialChatState);
  });

  it("生成途中でも履歴をクリアしてpendingを解除する", () => {
    const state = {
      messages: [{ id: "user-1", role: "user" as const, content: "hello" }],
      pending: true,
    };
    expect(chatReducer(state, { type: "clear" })).toEqual(initialChatState);
  });

  it("メッセージを残して履歴内の画像だけを削除する", () => {
    const state = {
      messages: [
        {
          id: "user-1",
          role: "user" as const,
          content: "これは？",
          image_data_url: "data:image/png;base64,AA==",
          image_name: "sample.png",
        },
      ],
      pending: false,
    };

    expect(chatReducer(state, { type: "remove-image", id: "user-1" }).messages).toEqual([
      { id: "user-1", role: "user", content: "これは？" },
    ]);
  });

  it("stream deltaを同じassistant messageへ追記する", () => {
    const pending = chatReducer(initialChatState, {
      type: "send-started",
      message: { id: "user-1", role: "user", content: "hello" },
    });
    const first = chatReducer(pending, { type: "stream-delta", id: "assistant-1", delta: "こん" });
    const second = chatReducer(first, {
      type: "stream-delta",
      id: "assistant-1",
      delta: "にちは",
    });
    const complete = chatReducer(second, { type: "stream-finished" });
    expect(complete.messages.at(-1)?.content).toBe("こんにちは");
    expect(complete.pending).toBe(false);
  });
});
