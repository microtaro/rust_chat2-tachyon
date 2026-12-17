import type {
  ChatHistoryMessage,
  ChatResponse,
  ErrorEnvelope,
  ModelLoadProgress,
  ModelsResponse,
  SamplingSettings,
} from "./types";

export class ChatApiError extends Error {
  constructor(
    public readonly code: string,
    message: string,
    public readonly status: number,
  ) {
    super(message);
    this.name = "ChatApiError";
  }
}

export class ChatStreamAbortedError extends Error {
  constructor() {
    super("生成を停止しました");
    this.name = "ChatStreamAbortedError";
  }
}

async function toApiError(response: Response): Promise<ChatApiError> {
  try {
    const body = (await response.json()) as ErrorEnvelope;
    if (body.error?.code && body.error.message) {
      return new ChatApiError(body.error.code, body.error.message, response.status);
    }
  } catch {
    // Clientへproxyや内部error本文をそのまま表示しない。
  }
  return new ChatApiError("request_failed", "通信に失敗しました", response.status);
}

export async function sendChat(
  message: string,
  enableThinking = false,
  history: ChatHistoryMessage[] = [],
  fetchImpl: typeof fetch = fetch,
  sampling?: SamplingSettings,
): Promise<ChatResponse> {
  try {
    const response = await fetchImpl("/api/chat", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        message,
        history,
        enable_thinking: enableThinking,
        ...(sampling ? { sampling } : {}),
      }),
    });
    if (!response.ok) throw await toApiError(response);
    const body = (await response.json()) as Partial<ChatResponse>;
    if (typeof body.message !== "string") {
      throw new ChatApiError("request_failed", "通信に失敗しました", response.status);
    }
    return { message: body.message };
  } catch (error) {
    if (error instanceof ChatApiError) throw error;
    throw new ChatApiError("request_failed", "通信に失敗しました", 0);
  }
}

type OpenAiStreamChunk = {
  choices?: Array<{ delta?: { content?: string | null } }>;
};

export async function sendChatStream(
  message: string,
  enableThinking: boolean,
  history: ChatHistoryMessage[],
  imageDataUrl: string | null,
  onDelta: (delta: string) => void,
  fetchImpl: typeof fetch = fetch,
  signal?: AbortSignal,
  sampling?: SamplingSettings,
): Promise<void> {
  try {
    const response = await fetchImpl("/api/chat/stream", {
      method: "POST",
      headers: { "content-type": "application/json" },
      signal,
      body: JSON.stringify({
        message,
        history,
        image_data_url: imageDataUrl,
        enable_thinking: enableThinking,
        ...(sampling ? { sampling } : {}),
      }),
    });
    if (!response.ok) throw await toApiError(response);
    if (!response.body) throw new ChatApiError("request_failed", "通信に失敗しました", 0);

    const reader = response.body.getReader();
    const decoder = new TextDecoder();
    let buffer = "";
    let receivedContent = false;

    const consumeLine = (line: string) => {
      const trimmed = line.trim();
      if (!trimmed.startsWith("data:")) return;
      const data = trimmed.slice(5).trim();
      if (!data || data === "[DONE]") return;
      const chunk = JSON.parse(data) as OpenAiStreamChunk;
      const delta = chunk.choices?.[0]?.delta?.content;
      if (typeof delta === "string" && delta.length > 0) {
        receivedContent = true;
        onDelta(delta);
      }
    };

    while (true) {
      const { value, done } = await reader.read();
      buffer += decoder.decode(value, { stream: !done });
      let newline = buffer.indexOf("\n");
      while (newline >= 0) {
        consumeLine(buffer.slice(0, newline));
        buffer = buffer.slice(newline + 1);
        newline = buffer.indexOf("\n");
      }
      if (done) break;
    }
    if (buffer.trim()) consumeLine(buffer);
    if (!receivedContent) {
      throw new ChatApiError("empty_stream", "モデルから応答がありませんでした", 502);
    }
  } catch (error) {
    if (signal?.aborted) throw new ChatStreamAbortedError();
    if (error instanceof ChatApiError) throw error;
    throw new ChatApiError("request_failed", "通信に失敗しました", 0);
  }
}

export async function checkHealth(fetchImpl: typeof fetch = fetch): Promise<boolean> {
  try {
    const response = await fetchImpl("/health");
    if (!response.ok) return false;
    const body = (await response.json()) as { ok?: boolean };
    return body.ok === true;
  } catch {
    return false;
  }
}

async function modelRequest(
  path: string,
  init: RequestInit | undefined,
  fetchImpl: typeof fetch,
): Promise<ModelsResponse> {
  try {
    const response = await fetchImpl(path, init);
    if (!response.ok) throw await toApiError(response);
    const body = (await response.json()) as ModelsResponse;
    if (!Array.isArray(body.models)) throw new Error("invalid models response");
    return {
      ...body,
      loaded_context_size: body.loaded_context_size ?? null,
      loaded_threads: body.loaded_threads ?? null,
      loaded_reasoning_budget: body.loaded_reasoning_budget ?? null,
      loaded_spec_draft_n_max: body.loaded_spec_draft_n_max ?? null,
      loaded_spec_draft_n_min: body.loaded_spec_draft_n_min ?? null,
      loaded_spec_draft_p_split: body.loaded_spec_draft_p_split ?? null,
      loaded_spec_draft_p_min: body.loaded_spec_draft_p_min ?? null,
      system: body.system ?? {
        logical_threads: navigator.hardwareConcurrency || 1,
        physical_cores: null,
        recommended_threads: navigator.hardwareConcurrency || 1,
      },
      models: body.models.map((model) => ({
        ...model,
        context_length: model.context_length ?? null,
      })),
    };
  } catch (error) {
    if (error instanceof ChatApiError) throw error;
    throw new ChatApiError("request_failed", "モデル操作に失敗しました", 0);
  }
}

export function getModels(fetchImpl: typeof fetch = fetch): Promise<ModelsResponse> {
  return modelRequest("/api/models", undefined, fetchImpl);
}

export async function getModelLoadProgress(
  fetchImpl: typeof fetch = fetch,
): Promise<ModelLoadProgress> {
  const response = await fetchImpl("/api/models/progress");
  if (!response.ok) throw await toApiError(response);
  return (await response.json()) as ModelLoadProgress;
}

export function loadModel(
  id: string,
  contextSize = 8192,
  threads = 1,
  reasoningBudget = -1,
  specDraftMax = 3,
  specDraftMin = 0,
  specDraftSplitProbability = 0.1,
  specDraftMinProbability = 0,
  fetchImpl: typeof fetch = fetch,
): Promise<ModelsResponse> {
  return modelRequest(
    "/api/models/load",
    {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        id,
        context_size: contextSize,
        threads,
        reasoning_budget: reasoningBudget,
        spec_draft_n_max: specDraftMax,
        spec_draft_n_min: specDraftMin,
        spec_draft_p_split: specDraftSplitProbability,
        spec_draft_p_min: specDraftMinProbability,
      }),
    },
    fetchImpl,
  );
}

export function unloadModel(fetchImpl: typeof fetch = fetch): Promise<ModelsResponse> {
  return modelRequest("/api/models/unload", { method: "POST" }, fetchImpl);
}
