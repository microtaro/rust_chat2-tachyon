import { describe, expect, it, vi } from "vitest";
import {
  ChatApiError,
  ChatStreamAbortedError,
  checkHealth,
  getModelLoadProgress,
  getModels,
  loadModel,
  sendChat,
  sendChatStream,
  unloadModel,
} from "../api";

describe("sendChat", () => {
  it("model responseを返す", async () => {
    const fetcher = vi.fn<typeof fetch>().mockResolvedValue(
      new Response(JSON.stringify({ message: "Hello from Gemma" }), {
        status: 200,
        headers: { "content-type": "application/json" },
      }),
    );

    await expect(sendChat("hello", false, [], fetcher)).resolves.toEqual({
      message: "Hello from Gemma",
    });
    expect(fetcher).toHaveBeenCalledWith("/api/chat", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ message: "hello", history: [], enable_thinking: false }),
    });
  });

  it("非2xx error envelopeをtyped errorへ変換する", async () => {
    const fetcher = vi.fn<typeof fetch>().mockResolvedValue(
      new Response(
        JSON.stringify({
          error: { code: "empty_message", message: "メッセージを入力してください" },
        }),
        { status: 400, headers: { "content-type": "application/json" } },
      ),
    );

    const error = await sendChat(" ", false, [], fetcher).catch((reason: unknown) => reason);
    expect(error).toBeInstanceOf(ChatApiError);
    expect(error).toMatchObject({
      code: "empty_message",
      message: "メッセージを入力してください",
      status: 400,
    });
  });

  it("error envelopeが読めない場合も内部本文を表示しない", async () => {
    const fetcher = vi
      .fn<typeof fetch>()
      .mockResolvedValue(new Response("proxy failure", { status: 502 }));
    await expect(sendChat("hello", false, [], fetcher)).rejects.toMatchObject({
      code: "request_failed",
      message: "通信に失敗しました",
      status: 502,
    });
  });

  it("network errorをuser-facing typed errorへ変換する", async () => {
    const fetcher = vi.fn<typeof fetch>().mockRejectedValue(new TypeError("Failed to fetch"));
    await expect(sendChat("hello", false, [], fetcher)).rejects.toMatchObject({
      code: "request_failed",
      message: "通信に失敗しました",
      status: 0,
    });
  });
});

it("思考モードをupstream指定として送る", async () => {
  const fetcher = vi
    .fn<typeof fetch>()
    .mockResolvedValue(new Response(JSON.stringify({ message: "ok" }), { status: 200 }));
  await sendChat("hello", true, [], fetcher);
  expect(fetcher).toHaveBeenCalledWith(
    "/api/chat",
    expect.objectContaining({
      body: JSON.stringify({ message: "hello", history: [], enable_thinking: true }),
    }),
  );
});

it("会話履歴を送る", async () => {
  const fetcher = vi
    .fn<typeof fetch>()
    .mockResolvedValue(new Response(JSON.stringify({ message: "ok" }), { status: 200 }));
  const history = [
    { role: "user" as const, content: "名前はミクロ" },
    { role: "assistant" as const, content: "覚えました" },
  ];
  await sendChat("名前は？", false, history, fetcher);
  expect(fetcher).toHaveBeenCalledWith(
    "/api/chat",
    expect.objectContaining({
      body: JSON.stringify({ message: "名前は？", history, enable_thinking: false }),
    }),
  );
});

describe("checkHealth", () => {
  it("ok trueだけを接続済みとする", async () => {
    const fetcher = vi
      .fn<typeof fetch>()
      .mockResolvedValue(new Response(JSON.stringify({ ok: true }), { status: 200 }));
    await expect(checkHealth(fetcher)).resolves.toBe(true);
  });
});

describe("sendChatStream", () => {
  it("分割されたSSE deltaを順番に通知する", async () => {
    const encoder = new TextEncoder();
    const body = new ReadableStream<Uint8Array>({
      start(controller) {
        controller.enqueue(encoder.encode('data: {"choices":[{"delta":{"content":"こん"}}]}\n'));
        controller.enqueue(
          encoder.encode(
            '\ndata: {"choices":[{"delta":{"content":"にちは"}}]}\n\ndata: [DONE]\n\n',
          ),
        );
        controller.close();
      },
    });
    const fetcher = vi.fn<typeof fetch>().mockResolvedValue(new Response(body, { status: 200 }));
    const deltas: string[] = [];
    await sendChatStream("hello", true, [], null, (delta) => deltas.push(delta), fetcher);
    expect(deltas.join("")).toBe("こんにちは");
    expect(fetcher).toHaveBeenCalledWith(
      "/api/chat/stream",
      expect.objectContaining({
        body: JSON.stringify({
          message: "hello",
          history: [],
          image_data_url: null,
          enable_thinking: true,
        }),
      }),
    );
  });

  it("添付画像をdata URLとして送る", async () => {
    const body = new ReadableStream<Uint8Array>({
      start(controller) {
        controller.enqueue(
          new TextEncoder().encode(
            'data: {"choices":[{"delta":{"content":"見えます"}}]}\n\ndata: [DONE]\n\n',
          ),
        );
        controller.close();
      },
    });
    const fetcher = vi.fn<typeof fetch>().mockResolvedValue(new Response(body, { status: 200 }));
    const image = "data:image/png;base64,AA==";
    await sendChatStream("これは？", false, [], image, () => undefined, fetcher);
    expect(fetcher).toHaveBeenCalledWith(
      "/api/chat/stream",
      expect.objectContaining({
        body: JSON.stringify({
          message: "これは？",
          history: [],
          image_data_url: image,
          enable_thinking: false,
        }),
      }),
    );
  });

  it("AbortSignalでstreamを停止する", async () => {
    const controller = new AbortController();
    controller.abort();
    const fetcher = vi
      .fn<typeof fetch>()
      .mockRejectedValue(new DOMException("aborted", "AbortError"));
    await expect(
      sendChatStream("長い回答", false, [], null, () => undefined, fetcher, controller.signal),
    ).rejects.toBeInstanceOf(ChatStreamAbortedError);
    expect(fetcher).toHaveBeenCalledWith(
      "/api/chat/stream",
      expect.objectContaining({ signal: controller.signal }),
    );
  });
});

describe("model API", () => {
  const response = {
    models: [
      {
        id: "model.gguf",
        name: "model",
        size_bytes: 10,
        mtp_mode: null,
        supports_vision: false,
        context_length: 131_072,
      },
    ],
    loaded_model_id: null,
    loaded_context_size: null,
    loaded_threads: null,
    loaded_reasoning_budget: null,
    loaded_spec_draft_n_max: null,
    loaded_spec_draft_n_min: null,
    loaded_spec_draft_p_split: null,
    loaded_spec_draft_p_min: null,
    system: {
      logical_threads: 16,
      physical_cores: 8,
      recommended_threads: 8,
    },
  };

  it("候補を取得する", async () => {
    const fetcher = vi
      .fn<typeof fetch>()
      .mockResolvedValue(new Response(JSON.stringify(response), { status: 200 }));
    await expect(getModels(fetcher)).resolves.toEqual(response);
    expect(fetcher).toHaveBeenCalledWith("/api/models", undefined);
  });

  it("旧Backend応答のcontext項目をnullへ正規化する", async () => {
    const legacyResponse = {
      models: [
        {
          id: "legacy.gguf",
          name: "legacy",
          size_bytes: 10,
          mtp_mode: null,
          supports_vision: false,
        },
      ],
      loaded_model_id: null,
    };
    const fetcher = vi
      .fn<typeof fetch>()
      .mockResolvedValue(new Response(JSON.stringify(legacyResponse), { status: 200 }));

    await expect(getModels(fetcher)).resolves.toMatchObject({
      loaded_context_size: null,
      models: [{ context_length: null }],
    });
  });

  it("選択したmodel IDをロードする", async () => {
    const fetcher = vi
      .fn<typeof fetch>()
      .mockResolvedValue(new Response(JSON.stringify(response), { status: 200 }));
    await loadModel("model.gguf", 16_384, 8, -1, 3, 0, 0.1, 0, fetcher);
    expect(fetcher).toHaveBeenCalledWith("/api/models/load", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        id: "model.gguf",
        context_size: 16_384,
        threads: 8,
        reasoning_budget: -1,
        spec_draft_n_max: 3,
        spec_draft_n_min: 0,
        spec_draft_p_split: 0.1,
        spec_draft_p_min: 0,
      }),
    });
  });

  it("llama.cpp由来のロード進捗を取得する", async () => {
    const progress = {
      loading: true,
      stages: ["text_model", "spec_model"],
      current: "text_model",
      value: 0.5,
    };
    const fetcher = vi
      .fn<typeof fetch>()
      .mockResolvedValue(new Response(JSON.stringify(progress), { status: 200 }));

    await expect(getModelLoadProgress(fetcher)).resolves.toEqual(progress);
    expect(fetcher).toHaveBeenCalledWith("/api/models/progress");
  });

  it("モデルをアンロードする", async () => {
    const fetcher = vi
      .fn<typeof fetch>()
      .mockResolvedValue(new Response(JSON.stringify(response), { status: 200 }));
    await unloadModel(fetcher);
    expect(fetcher).toHaveBeenCalledWith("/api/models/unload", { method: "POST" });
  });
});
