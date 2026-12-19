import { useEffect, useReducer, useRef, useState, type KeyboardEvent } from "react";
import {
  Bot,
  Brain,
  Circle,
  LoaderCircle,
  MessageSquarePlus,
  Paperclip,
  Send,
  Settings,
  Square,
  Trash2,
  Unplug,
  User,
  X,
} from "lucide-react";

import { Button } from "@/components/ui/button";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Textarea } from "@/components/ui/textarea";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { ThemeToggle } from "@/features/theme/ThemeToggle";
import { useToastStore } from "@/stores/toast";

import {
  ChatStreamAbortedError,
  checkHealth,
  getModelLoadProgress,
  getModels,
  loadModel,
  sendChatStream,
  unloadModel,
} from "./api";
import { chatReducer, initialChatState } from "./chat-state";
import {
  DEFAULT_CONTEXT_SETTINGS,
  MAX_CONTEXT_SIZE,
  MIN_CONTEXT_SIZE,
  contextSizeForLoad,
  effectiveContextSize,
  readContextSettings,
  validCustomSize,
  writeContextSettings,
  type ContextSettings,
} from "./context-settings";
import { readImageDataUrl, validateImage } from "./image-upload";
import { ImageViewerDialog } from "./ImageViewerDialog";
import {
  markCustom,
  presetSettings,
  readInferenceSettings,
  recommendedThreads,
  reasoningBudgetOption,
  reasoningBudgetValue,
  validInferenceSettings,
  writeInferenceSettings,
  type InferenceSettings,
} from "./inference-settings";
import { MarkdownMessage } from "./MarkdownMessage";
import {
  formatContextSize,
  formatModelSize,
  loadProgressPercent,
  loadStageLabel,
} from "./model-display";
import type { ModelLoadProgress, ModelsResponse } from "./types";

export function ChatPage() {
  const [state, dispatch] = useReducer(chatReducer, initialChatState);
  const [input, setInput] = useState("");
  const [connected, setConnected] = useState<boolean | null>(null);
  const [models, setModels] = useState<ModelsResponse>({
    models: [],
    loaded_model_id: null,
    loaded_context_size: null,
    loaded_threads: null,
    loaded_reasoning_budget: null,
    loaded_spec_draft_n_max: null,
    loaded_spec_draft_n_min: null,
    loaded_spec_draft_p_split: null,
    loaded_spec_draft_p_min: null,
    system: { logical_threads: 1, physical_cores: null, recommended_threads: 1 },
  });
  const [selectedModelId, setSelectedModelId] = useState("");
  const [modelPending, setModelPending] = useState(false);
  const [loadProgress, setLoadProgress] = useState<ModelLoadProgress | null>(null);
  const [thinkingEnabled, setThinkingEnabled] = useState(false);
  const [resetIntent, setResetIntent] = useState<"clear" | "new" | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [contextSettings, setContextSettings] = useState<ContextSettings>(() =>
    typeof window === "undefined"
      ? DEFAULT_CONTEXT_SETTINGS
      : readContextSettings(window.localStorage),
  );
  const [draftContextSettings, setDraftContextSettings] = useState(contextSettings);
  const initialRecommendedThreads =
    typeof navigator === "undefined" ? 1 : recommendedThreads(navigator.hardwareConcurrency);
  const [inferenceSettings, setInferenceSettings] = useState<InferenceSettings>(() =>
    typeof window === "undefined"
      ? presetSettings("gemma4", initialRecommendedThreads)
      : readInferenceSettings(window.localStorage, initialRecommendedThreads),
  );
  const [draftInferenceSettings, setDraftInferenceSettings] = useState(inferenceSettings);
  const [advancedSettingsOpen, setAdvancedSettingsOpen] = useState(false);
  const messagesEndRef = useRef<HTMLDivElement>(null);
  const imageInputRef = useRef<HTMLInputElement>(null);
  const streamAbortRef = useRef<AbortController | null>(null);
  const [imageAttachment, setImageAttachment] = useState<{
    name: string;
    dataUrl: string;
  } | null>(null);
  const [viewingImage, setViewingImage] = useState<{ src: string; alt: string } | null>(null);
  const lastMessageLength = state.messages.at(-1)?.content.length ?? 0;
  const previousMessageCountRef = useRef(state.messages.length);

  useEffect(() => {
    let active = true;
    void checkHealth().then((ok) => {
      if (active) setConnected(ok);
    });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    if (!modelPending || loadProgress === null) return;
    let active = true;
    const update = () => {
      void getModelLoadProgress()
        .then((progress) => {
          if (active && progress.loading) setLoadProgress(progress);
        })
        .catch(() => undefined);
    };
    update();
    const timer = window.setInterval(update, 200);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, [modelPending, loadProgress !== null]);

  useEffect(() => {
    const frame = window.requestAnimationFrame(() => {
      const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
      const messageAdded = state.messages.length !== previousMessageCountRef.current;
      messagesEndRef.current?.scrollIntoView({
        behavior: !reducedMotion && messageAdded && !state.pending ? "smooth" : "auto",
        block: "end",
      });
      previousMessageCountRef.current = state.messages.length;
    });
    return () => window.cancelAnimationFrame(frame);
  }, [lastMessageLength, state.messages.length, state.pending]);

  useEffect(() => {
    if (!state.pending) return;
    const stopOnEscape = (event: globalThis.KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      streamAbortRef.current?.abort();
    };
    window.addEventListener("keydown", stopOnEscape);
    return () => window.removeEventListener("keydown", stopOnEscape);
  }, [state.pending]);

  useEffect(() => {
    let active = true;
    void getModels()
      .then((response) => {
        if (!active) return;
        setModels(response);
        setSelectedModelId(response.loaded_model_id ?? "");
        const settings = readInferenceSettings(
          window.localStorage,
          response.system.recommended_threads,
        );
        setInferenceSettings(settings);
        setDraftInferenceSettings(settings);
      })
      .catch((error: unknown) => {
        if (active)
          useToastStore
            .getState()
            .show(error instanceof Error ? error.message : "モデル一覧を取得できませんでした");
      });
    return () => {
      active = false;
    };
  }, []);

  const runModelAction = async (
    action: "load" | "unload",
    loadSettings: ContextSettings = contextSettings,
    runtimeSettings: InferenceSettings = inferenceSettings,
    modelId: string = selectedModelId,
  ) => {
    if (modelPending || (action === "load" && !modelId)) return;
    setModelPending(true);
    if (action === "load") {
      setLoadProgress({ loading: true, stages: [], current: null, value: 0 });
    }
    try {
      const response =
        action === "load"
          ? await loadModel(
              modelId,
              contextSizeForLoad(loadSettings),
              runtimeSettings.threads,
              runtimeSettings.reasoningBudget,
              runtimeSettings.specDraftMax,
              runtimeSettings.specDraftMin,
              runtimeSettings.specDraftSplitProbability,
              runtimeSettings.specDraftMinProbability,
            )
          : await unloadModel();
      setModels(response);
      setConnected(action === "load" ? true : null);
    } catch (error) {
      useToastStore
        .getState()
        .show(error instanceof Error ? error.message : "モデル操作に失敗しました");
    } finally {
      setModelPending(false);
      setLoadProgress(null);
    }
  };

  const selectModel = (modelId: string) => {
    setSelectedModelId(modelId);
    if (models.loaded_model_id !== null) return;
    const model = models.models.find((candidate) => candidate.id === modelId);
    const contextSize = model ? effectiveContextSize(contextSettings, model.context_length) : null;
    if (
      model === undefined ||
      contextSize === null ||
      contextSize > (model.context_length ?? MAX_CONTEXT_SIZE)
    ) {
      useToastStore.getState().show("この設定ではモデルをロードできません");
      return;
    }
    void runModelAction("load", contextSettings, inferenceSettings, modelId);
  };

  const submit = async () => {
    const message = input.trim();
    if (!message || state.pending) return;

    const submittedImage = imageAttachment;
    const controller = new AbortController();
    streamAbortRef.current = controller;
    setInput("");
    setImageAttachment(null);
    dispatch({
      type: "send-started",
      message: {
        id: crypto.randomUUID(),
        role: "user",
        content: message,
        image_data_url: submittedImage?.dataUrl,
        image_name: submittedImage?.name,
      },
    });

    try {
      const history = state.messages.map(({ role, content, image_data_url }) => ({
        role,
        content,
        image_data_url,
      }));
      const assistantId = crypto.randomUUID();
      await sendChatStream(
        message,
        thinkingEnabled,
        history,
        submittedImage?.dataUrl ?? null,
        (delta) => dispatch({ type: "stream-delta", id: assistantId, delta }),
        fetch,
        controller.signal,
        {
          temperature: inferenceSettings.temperature,
          top_p: inferenceSettings.topP,
          top_k: inferenceSettings.topK,
          repeat_penalty: inferenceSettings.repeatPenalty,
        },
      );
      dispatch({ type: "stream-finished" });
      setConnected(true);
    } catch (error) {
      if (error instanceof ChatStreamAbortedError) {
        dispatch({ type: "stream-finished" });
        return;
      }
      dispatch({ type: "send-failed" });
      setConnected(false);
      setInput(message);
      setImageAttachment(submittedImage);
      const text = error instanceof Error ? error.message : "通信に失敗しました";
      useToastStore.getState().show(text);
    } finally {
      if (streamAbortRef.current === controller) streamAbortRef.current = null;
    }
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.nativeEvent.isComposing || event.key !== "Enter" || event.shiftKey) return;
    event.preventDefault();
    void submit();
  };

  const handleImageFile = async (file: File | undefined) => {
    if (!file) return;
    const validationError = validateImage(file);
    if (validationError) {
      useToastStore.getState().show(validationError);
      return;
    }
    try {
      setImageAttachment({ name: file.name, dataUrl: await readImageDataUrl(file) });
    } catch {
      useToastStore.getState().show("画像を読み込めませんでした");
    } finally {
      if (imageInputRef.current) imageInputRef.current.value = "";
    }
  };

  const statusLabel = connected === null ? "確認中" : connected ? "接続済み" : "未接続";
  const loadedModel = models.models.find((model) => model.id === models.loaded_model_id);
  const selectedModel = models.models.find((model) => model.id === selectedModelId);
  const modelLoaded = models.loaded_model_id !== null;
  const selectedContextSize = selectedModel
    ? effectiveContextSize(contextSettings, selectedModel.context_length)
    : null;
  const selectedSettingAllowed =
    selectedModel !== undefined &&
    selectedContextSize !== null &&
    selectedContextSize <= (selectedModel.context_length ?? MAX_CONTEXT_SIZE);
  const tachyon = models.models.some((model) => model.id === "mobile.tmg");
  const selectedModelLoaded = models.loaded_model_id === selectedModelId;
  const loadPercent = loadProgress
    ? loadProgressPercent(loadProgress.stages, loadProgress.current, loadProgress.value)
    : 0;

  const openSettings = () => {
    setDraftContextSettings(contextSettings);
    setDraftInferenceSettings(inferenceSettings);
    setSettingsOpen(true);
  };

  const saveSettings = () => {
    const maximum = selectedModel?.context_length ?? null;
    const draftEffective = effectiveContextSize(draftContextSettings, maximum);
    if (
      draftContextSettings.mode === "custom" &&
      !validCustomSize(draftContextSettings.customSize)
    ) {
      useToastStore.getState().show("512～1,048,576の範囲でコンテキストを入力してください");
      return;
    }
    if (!validInferenceSettings(draftInferenceSettings)) {
      useToastStore.getState().show("生成設定の値を入力範囲内にしてください");
      return;
    }
    setContextSettings(draftContextSettings);
    setInferenceSettings(draftInferenceSettings);
    writeContextSettings(window.localStorage, draftContextSettings);
    writeInferenceSettings(window.localStorage, draftInferenceSettings);
    setSettingsOpen(false);
    if (
      models.loaded_model_id === selectedModelId &&
      (maximum === null || draftEffective === null || draftEffective <= maximum) &&
      (models.loaded_context_size !== draftEffective ||
        models.loaded_threads !== draftInferenceSettings.threads ||
        models.loaded_reasoning_budget !== draftInferenceSettings.reasoningBudget ||
        (!tachyon &&
          (models.loaded_spec_draft_n_max !== draftInferenceSettings.specDraftMax ||
            models.loaded_spec_draft_n_min !== draftInferenceSettings.specDraftMin ||
            models.loaded_spec_draft_p_split !== draftInferenceSettings.specDraftSplitProbability ||
            models.loaded_spec_draft_p_min !== draftInferenceSettings.specDraftMinProbability)))
    ) {
      void runModelAction("load", draftContextSettings, draftInferenceSettings);
    }
  };

  const requestReset = (intent: "clear" | "new") => {
    if (state.pending) {
      streamAbortRef.current?.abort();
      dispatch({ type: "stream-finished" });
    }
    if (state.messages.length === 0) {
      resetChat(intent);
      return;
    }
    setResetIntent(intent);
  };

  const resetChat = (intent: "clear" | "new") => {
    dispatch({ type: "clear" });
    if (intent === "new") {
      setInput("");
      setImageAttachment(null);
      setThinkingEnabled(false);
    }
    setResetIntent(null);
  };

  return (
    <main className="bg-background flex min-h-screen items-center justify-center p-2 sm:p-4">
      <section className="bg-card shadow-subtle flex h-[min(960px,calc(100vh-1rem))] w-full max-w-4xl flex-col overflow-hidden rounded-xl border sm:h-[min(960px,calc(100vh-2rem))]">
        <header className="bg-card flex items-center gap-4 border-b px-5 py-3 sm:px-6">
          <div className="mr-auto shrink-0">
            <h1 className="text-lg font-semibold">Rust Chat</h1>
            <div
              className="text-muted-foreground flex items-center gap-2 text-sm"
              aria-live="polite"
            >
              <span>Local model chat</span>
              <span aria-hidden="true">·</span>
              <Circle
                className={
                  connected
                    ? "text-status-connected fill-status-connected size-2"
                    : "fill-muted-foreground text-muted-foreground size-2"
                }
              />
              <span>{statusLabel}</span>
            </div>
          </div>
          <div className="flex min-w-0 flex-col items-end gap-1.5">
            <div className="flex min-w-0 items-center gap-2">
              <label className="min-w-0 text-sm">
                <span className="sr-only">モデル</span>
                <select
                  className="bg-background h-9 w-48 min-w-0 rounded-md border px-3 text-sm sm:w-56"
                  value={selectedModelId}
                  onChange={(event) => selectModel(event.target.value)}
                  disabled={modelPending || models.models.length === 0}
                  aria-label="モデルを選択"
                >
                  <option value="" disabled>
                    {models.models.length === 0 ? "モデル候補なし" : "モデルを選択（未ロード）"}
                  </option>
                  {models.models.map((model) => (
                    <option key={model.id} value={model.id}>
                      {model.name}
                      {!tachyon && model.mtp_mode ? "  MTP対応" : ""}
                      {model.supports_vision ? "  ◉" : ""}
                      {`  ${formatModelSize(model.size_bytes)}`}
                    </option>
                  ))}
                </select>
              </label>
              {selectedModel && (
                <p
                  className="text-muted-foreground shrink-0 whitespace-nowrap text-xs"
                  aria-label={`モデルサイズ ${formatModelSize(selectedModel.size_bytes)}、設定コンテキスト ${formatContextSize(selectedContextSize)}`}
                >
                  {formatModelSize(selectedModel.size_bytes)} · context{" "}
                  {formatContextSize(selectedContextSize)}
                </p>
              )}
              <Button
                type="button"
                size="sm"
                variant={selectedModelLoaded ? "outline" : "default"}
                onClick={() => void runModelAction(selectedModelLoaded ? "unload" : "load")}
                disabled={
                  modelPending ||
                  !selectedModelId ||
                  (!selectedModelLoaded && !selectedSettingAllowed)
                }
              >
                {modelPending && <LoaderCircle className="size-4 animate-spin" />}
                {selectedModelLoaded && !modelPending && <Unplug className="size-4" />}
                {selectedModelLoaded ? "EJECT" : "LOAD"}
              </Button>
              <Button
                type="button"
                variant="ghost"
                size="icon"
                onClick={openSettings}
                disabled={modelPending || state.pending}
                aria-label="ロード設定"
                title="ロード設定"
              >
                <Settings className="size-4" />
              </Button>
              <span className="bg-border mx-1 h-5 w-px" aria-hidden="true" />
              <ThemeToggle />
            </div>
            <div className="flex items-center gap-1">
              <Button type="button" variant="ghost" size="sm" onClick={() => requestReset("new")}>
                <MessageSquarePlus className="size-4" />
                新規
              </Button>
              <Button
                type="button"
                variant="ghost"
                size="icon"
                onClick={() => requestReset("clear")}
                disabled={state.messages.length === 0}
                aria-label="チャット履歴をクリア"
                title="チャット履歴をクリア"
              >
                <Trash2 className="size-4" />
              </Button>
            </div>
          </div>
        </header>

        {loadProgress !== null && (
          <div className="bg-card border-b px-5 py-3 sm:px-6" role="status" aria-live="polite">
            <div className="mb-2 flex items-center justify-between gap-4 text-xs">
              <span className="font-medium">
                {loadStageLabel(loadProgress.current)}
                {selectedContextSize ? ` · context ${formatContextSize(selectedContextSize)}` : ""}
              </span>
              <span className="text-muted-foreground tabular-nums">{Math.round(loadPercent)}%</span>
            </div>
            <div
              className="bg-muted h-1.5 overflow-hidden rounded-full"
              role="progressbar"
              aria-label="モデルのロード進捗"
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={Math.round(loadPercent)}
            >
              <div
                className="bg-primary h-full rounded-full transition-[width] duration-300"
                style={{ width: `${loadPercent}%` }}
              />
            </div>
            <p className="text-muted-foreground mt-2 text-xs">
              llama.cppが通知する実際のロード段階を表示しています。
            </p>
          </div>
        )}

        <ScrollArea className="min-h-0 flex-1">
          <div className="mx-auto flex min-h-full max-w-3xl flex-col gap-5 p-5 sm:p-8">
            {state.messages.length === 0 ? (
              <div className="text-muted-foreground flex flex-1 flex-col items-center justify-center gap-3 py-16 text-center">
                <Bot className="size-10" />
                <div>
                  <p className="text-foreground font-medium">メッセージを送って疎通を確認</p>
                  <p className="mt-1 text-sm">ローカル推論モデルへメッセージを送信します。</p>
                </div>
              </div>
            ) : (
              state.messages.map((message) => {
                const isUser = message.role === "user";
                return (
                  <article
                    key={message.id}
                    className={`flex gap-3 ${isUser ? "justify-end" : "justify-start"}`}
                  >
                    {!isUser && <Bot className="mt-2 size-5 shrink-0" aria-hidden="true" />}
                    <div className="bg-card max-w-[80%] rounded-lg border px-4 py-3">
                      {message.image_data_url && (
                        <div className="relative mb-3">
                          <button
                            type="button"
                            className="block cursor-zoom-in rounded-lg focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:outline-none"
                            onClick={() =>
                              setViewingImage({
                                src: message.image_data_url!,
                                alt: message.image_name ?? "添付画像",
                              })
                            }
                            aria-label="画像を拡大表示"
                          >
                            <img
                              src={message.image_data_url}
                              alt={message.image_name ?? "添付画像"}
                              className="max-h-80 max-w-full rounded-lg border object-contain"
                            />
                          </button>
                          <Button
                            type="button"
                            size="icon"
                            variant="secondary"
                            className="absolute top-2 right-2 size-8 shadow-sm"
                            onClick={() => dispatch({ type: "remove-image", id: message.id })}
                            aria-label="履歴から画像を削除"
                            title="履歴から画像を削除"
                          >
                            <X className="size-4" />
                          </Button>
                        </div>
                      )}
                      <p
                        className={`text-muted-foreground mb-1 text-xs font-medium ${
                          isUser ? "text-right" : "text-left"
                        }`}
                        aria-hidden="true"
                      >
                        {isUser ? "ユーザー" : "アシスタント"}
                      </p>
                      <div>
                        <span className="sr-only">{isUser ? "ユーザー: " : "アシスタント: "}</span>
                        <MarkdownMessage content={message.content} />
                      </div>
                    </div>
                    {isUser && <User className="mt-2 size-5 shrink-0" aria-hidden="true" />}
                  </article>
                );
              })
            )}
            {state.pending && (
              <p className="text-muted-foreground text-sm" role="status">
                応答を待っています…
              </p>
            )}
            <div ref={messagesEndRef} aria-hidden="true" />
          </div>
        </ScrollArea>

        <div className="bg-card border-t p-4 sm:p-5">
          <div className="mx-auto flex max-w-3xl items-end gap-3">
            <input
              ref={imageInputRef}
              type="file"
              accept="image/png,image/jpeg,image/webp,image/gif,image/bmp"
              className="sr-only"
              aria-label="画像を選択"
              onChange={(event) => void handleImageFile(event.target.files?.[0])}
            />
            <Button
              type="button"
              size="icon"
              variant="outline"
              onClick={() => imageInputRef.current?.click()}
              disabled={
                state.pending || modelPending || !modelLoaded || !loadedModel?.supports_vision
              }
              aria-label="画像を添付"
              title={
                loadedModel?.supports_vision ? "画像を添付" : "このモデルは画像入力に未対応です"
              }
            >
              <Paperclip className="size-4" />
            </Button>
            <Button
              type="button"
              size="icon"
              variant={thinkingEnabled ? "default" : "outline"}
              onClick={() => setThinkingEnabled((enabled) => !enabled)}
              disabled={state.pending || modelPending}
              aria-label="Thinking"
              aria-pressed={thinkingEnabled}
              title={thinkingEnabled ? "Thinkingを無効にする" : "Thinkingを有効にする"}
            >
              <Brain className="size-4" />
            </Button>
            <Textarea
              value={input}
              onChange={(event) => setInput(event.target.value)}
              onKeyDown={handleKeyDown}
              placeholder="メッセージを入力…"
              aria-label="メッセージ"
              className="max-h-40 min-h-11 resize-none"
              disabled={state.pending || modelPending || !modelLoaded}
            />
            <Button
              type="button"
              variant={state.pending ? "destructive" : "default"}
              onClick={() => (state.pending ? streamAbortRef.current?.abort() : void submit())}
              disabled={
                !state.pending && (modelPending || !modelLoaded || input.trim().length === 0)
              }
              aria-label={state.pending ? "生成を停止" : "送信"}
              title={state.pending ? "生成を停止（Esc）" : "送信"}
            >
              {state.pending ? (
                <Square className="size-4 fill-current" />
              ) : (
                <Send className="size-4" />
              )}
              <span className="hidden sm:inline">{state.pending ? "停止" : "送信"}</span>
            </Button>
          </div>
          {imageAttachment && (
            <div className="bg-muted/40 mx-auto mt-3 flex max-w-3xl items-center gap-3 rounded-lg border p-2">
              <img
                src={imageAttachment.dataUrl}
                alt={imageAttachment.name}
                className="h-20 w-24 shrink-0 rounded-md border object-contain"
              />
              <span className="min-w-0 flex-1 truncate text-sm">{imageAttachment.name}</span>
              <Button
                type="button"
                size="icon"
                variant="ghost"
                onClick={() => setImageAttachment(null)}
                aria-label="添付画像を削除"
              >
                <X className="size-4" />
              </Button>
            </div>
          )}
          <p className="text-muted-foreground mx-auto mt-2 max-w-3xl text-xs">
            {modelLoaded
              ? state.pending
                ? "Escで生成を停止"
                : "Enterで送信・Shift+Enterで改行"
              : "モデルを選択してロードするとチャットを開始できます"}
          </p>
        </div>
      </section>
      <ImageViewerDialog
        image={viewingImage}
        onOpenChange={(open) => {
          if (!open) setViewingImage(null);
        }}
      />
      <Dialog open={settingsOpen} onOpenChange={setSettingsOpen}>
        <DialogContent
          aria-labelledby="model-settings-title"
          className="max-h-[90vh] overflow-y-auto sm:max-w-2xl"
        >
          <DialogHeader>
            <DialogTitle id="model-settings-title">モデル・生成設定</DialogTitle>
            <DialogDescription>
              プリセットを開始値にして、モデルのロード方法と回答の生成方法を調整します。
            </DialogDescription>
          </DialogHeader>
          <fieldset className="space-y-3">
            <legend className="mb-2 text-sm font-medium">コンテキストサイズ</legend>
            <label className="flex cursor-pointer items-start gap-3 rounded-lg border p-3 text-sm">
              <input
                type="radio"
                name="context-mode"
                value="model_max"
                checked={draftContextSettings.mode === "model_max"}
                onChange={() =>
                  setDraftContextSettings((current) => ({ ...current, mode: "model_max" }))
                }
              />
              <span>
                <span className="block font-medium">自動（選択モデルの最大値）</span>
                <span className="text-muted-foreground mt-1 block text-xs">
                  ロード時にモデル情報から最大値を決定します。RAM・VRAM使用量が増える場合があります。
                </span>
              </span>
            </label>
            <label className="flex cursor-pointer items-start gap-3 rounded-lg border p-3 text-sm">
              <input
                type="radio"
                name="context-mode"
                value="custom"
                checked={draftContextSettings.mode === "custom"}
                onChange={() =>
                  setDraftContextSettings((current) => ({ ...current, mode: "custom" }))
                }
              />
              <span className="min-w-0 flex-1">
                <span className="block font-medium">固定値</span>
                <input
                  type="number"
                  min={MIN_CONTEXT_SIZE}
                  max={MAX_CONTEXT_SIZE}
                  step={512}
                  value={draftContextSettings.customSize}
                  onFocus={() =>
                    setDraftContextSettings((current) => ({ ...current, mode: "custom" }))
                  }
                  onChange={(event) =>
                    setDraftContextSettings((current) => ({
                      ...current,
                      mode: "custom",
                      customSize: event.target.valueAsNumber,
                    }))
                  }
                  aria-label="任意のコンテキストサイズ"
                  className="bg-background mt-2 h-9 w-full rounded-md border px-3"
                />
                <span className="text-muted-foreground mt-1 block text-xs">
                  {MIN_CONTEXT_SIZE.toLocaleString("ja-JP")}～
                  {MAX_CONTEXT_SIZE.toLocaleString("ja-JP")}トークン（既定値 8,192）
                </span>
              </span>
            </label>
          </fieldset>
          <fieldset className="space-y-3 border-t pt-4">
            <legend className="mb-2 text-sm font-medium">モデル系統プリセット</legend>
            <div className="grid grid-cols-2 gap-3">
              {(["gemma4", "qwen35"] as const).map((preset) => (
                <label
                  key={preset}
                  className="flex cursor-pointer items-center gap-3 rounded-lg border p-3 text-sm"
                >
                  <input
                    type="radio"
                    name="model-preset"
                    value={preset}
                    checked={draftInferenceSettings.preset === preset}
                    onChange={() =>
                      setDraftInferenceSettings(
                        presetSettings(preset, models.system.recommended_threads),
                      )
                    }
                  />
                  <span className="font-medium">
                    {preset === "gemma4" ? "Gemma 4" : "Qwen 3.5"}
                  </span>
                </label>
              ))}
            </div>
            {draftInferenceSettings.preset === "custom" && (
              <p className="text-muted-foreground text-xs">個別値を編集中です。</p>
            )}
          </fieldset>
          <fieldset className="space-y-3 border-t pt-4">
            <legend className="mb-2 text-sm font-medium">生成パラメータ</legend>
            <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
              <label className="text-sm">
                <span className="mb-1 block">Temperature</span>
                <input
                  type="number"
                  min={0}
                  max={2}
                  step={0.05}
                  value={draftInferenceSettings.temperature}
                  onChange={(event) =>
                    setDraftInferenceSettings((current) =>
                      markCustom({ ...current, temperature: event.target.valueAsNumber }),
                    )
                  }
                  className="bg-background h-9 w-full rounded-md border px-3"
                />
              </label>
              <label className="text-sm">
                <span className="mb-1 block">Top P</span>
                <input
                  type="number"
                  min={0}
                  max={1}
                  step={0.05}
                  value={draftInferenceSettings.topP}
                  onChange={(event) =>
                    setDraftInferenceSettings((current) =>
                      markCustom({ ...current, topP: event.target.valueAsNumber }),
                    )
                  }
                  className="bg-background h-9 w-full rounded-md border px-3"
                />
              </label>
              <label className="text-sm">
                <span className="mb-1 block">Top K</span>
                <input
                  type="number"
                  min={0}
                  max={1000}
                  step={1}
                  value={draftInferenceSettings.topK}
                  onChange={(event) =>
                    setDraftInferenceSettings((current) =>
                      markCustom({ ...current, topK: event.target.valueAsNumber }),
                    )
                  }
                  className="bg-background h-9 w-full rounded-md border px-3"
                />
              </label>
              <label className="text-sm">
                <span className="mb-1 block">Repeat penalty</span>
                <input
                  type="number"
                  min={0.5}
                  max={2}
                  step={0.05}
                  value={draftInferenceSettings.repeatPenalty}
                  onChange={(event) =>
                    setDraftInferenceSettings((current) =>
                      markCustom({ ...current, repeatPenalty: event.target.valueAsNumber }),
                    )
                  }
                  className="bg-background h-9 w-full rounded-md border px-3"
                />
              </label>
            </div>
          </fieldset>
          <fieldset className="space-y-3 border-t pt-4">
            <legend className="mb-2 text-sm font-medium">CPU</legend>
            <label className="block text-sm">
              <span className="mb-1 block">推論スレッド数</span>
              <input
                type="number"
                min={1}
                max={512}
                step={1}
                value={draftInferenceSettings.threads}
                onChange={(event) =>
                  setDraftInferenceSettings((current) =>
                    markCustom({ ...current, threads: event.target.valueAsNumber }),
                  )
                }
                className="bg-background h-9 w-full rounded-md border px-3 sm:w-40"
              />
              <span className="text-muted-foreground mt-1 block text-xs">
                検出: 論理{models.system.logical_threads}スレッド
                {models.system.physical_cores ? `・物理${models.system.physical_cores}コア` : ""}
                ／推奨 {models.system.recommended_threads}
              </span>
            </label>
          </fieldset>
          <div className="border-t pt-4">
            <Button
              type="button"
              variant="ghost"
              className="px-0"
              onClick={() => setAdvancedSettingsOpen((open) => !open)}
              aria-expanded={advancedSettingsOpen}
            >
              詳細設定 {advancedSettingsOpen ? "−" : "+"}
            </Button>
            {advancedSettingsOpen && (
              <div className="mt-3 space-y-3 text-sm">
                <label className="block">
                  <span className="mb-1 block">思考の長さ</span>
                  <select
                    value={reasoningBudgetOption(draftInferenceSettings.reasoningBudget)}
                    onChange={(event) => {
                      const option = event.target.value;
                      if (option === "custom") {
                        setDraftInferenceSettings((current) =>
                          markCustom({ ...current, reasoningBudget: 1536 }),
                        );
                        return;
                      }
                      setDraftInferenceSettings((current) =>
                        markCustom({
                          ...current,
                          reasoningBudget: reasoningBudgetValue(
                            option as "model_default" | "0" | "512" | "1024" | "2048" | "4096",
                          ),
                        }),
                      );
                    }}
                    className="bg-background h-9 w-full rounded-md border px-3 sm:w-64"
                  >
                    <option value="model_default">モデルに任せる（既定）</option>
                    <option value="0">思考なし</option>
                    <option value="512">短め（512）</option>
                    <option value="1024">標準（1,024）</option>
                    <option value="2048">長め（2,048）</option>
                    <option value="4096">拡張（4,096）</option>
                    <option value="custom">カスタム</option>
                  </select>
                </label>
                {reasoningBudgetOption(draftInferenceSettings.reasoningBudget) === "custom" && (
                  <label className="block">
                    <span className="mb-1 block">最大思考トークン数</span>
                    <input
                      type="number"
                      min={1}
                      max={1_048_576}
                      step={1}
                      value={draftInferenceSettings.reasoningBudget}
                      onChange={(event) =>
                        setDraftInferenceSettings((current) =>
                          markCustom({ ...current, reasoningBudget: event.target.valueAsNumber }),
                        )
                      }
                      className="bg-background h-9 w-full rounded-md border px-3 sm:w-48"
                    />
                  </label>
                )}
                <p className="text-muted-foreground text-xs">
                  思考ON時だけ使用します。長くするほど難問に時間を使えますが、回答開始が遅くなります。変更時はモデルを再ロードします。
                </p>
                {tachyon && (
                  <p className="text-muted-foreground border-t pt-3 text-xs">
                    先読みはモデル選択欄で切り替えます。MTP使用時は1トークン先を予測します。
                  </p>
                )}
                <fieldset hidden={tachyon} className="border-t pt-3">
                  <legend className="mb-2 font-medium">投機的デコーディング</legend>
                  <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                    <label>
                      <span className="mb-1 block">最大ドラフト数</span>
                      <input
                        type="number"
                        min={0}
                        max={1024}
                        step={1}
                        value={draftInferenceSettings.specDraftMax}
                        onChange={(event) =>
                          setDraftInferenceSettings((current) =>
                            markCustom({ ...current, specDraftMax: event.target.valueAsNumber }),
                          )
                        }
                        className="bg-background h-9 w-full rounded-md border px-3"
                      />
                    </label>
                    <label>
                      <span className="mb-1 block">最小ドラフト数</span>
                      <input
                        type="number"
                        min={0}
                        max={draftInferenceSettings.specDraftMax}
                        step={1}
                        value={draftInferenceSettings.specDraftMin}
                        onChange={(event) =>
                          setDraftInferenceSettings((current) =>
                            markCustom({ ...current, specDraftMin: event.target.valueAsNumber }),
                          )
                        }
                        className="bg-background h-9 w-full rounded-md border px-3"
                      />
                    </label>
                    <label>
                      <span className="mb-1 block">分岐確率</span>
                      <input
                        type="number"
                        min={0}
                        max={1}
                        step={0.01}
                        value={draftInferenceSettings.specDraftSplitProbability}
                        onChange={(event) =>
                          setDraftInferenceSettings((current) =>
                            markCustom({
                              ...current,
                              specDraftSplitProbability: event.target.valueAsNumber,
                            }),
                          )
                        }
                        className="bg-background h-9 w-full rounded-md border px-3"
                      />
                    </label>
                    <label>
                      <span className="mb-1 block">最小採用確率</span>
                      <input
                        type="number"
                        min={0}
                        max={1}
                        step={0.01}
                        value={draftInferenceSettings.specDraftMinProbability}
                        onChange={(event) =>
                          setDraftInferenceSettings((current) =>
                            markCustom({
                              ...current,
                              specDraftMinProbability: event.target.valueAsNumber,
                            }),
                          )
                        }
                        className="bg-background h-9 w-full rounded-md border px-3"
                      />
                    </label>
                  </div>
                  <p className="text-muted-foreground mt-2 text-xs">
                    llama.cpp既定値:
                    最大3・最小0・分岐0.10・最小採用0.00。変更時はモデルを再ロードします。
                  </p>
                </fieldset>
              </div>
            )}
          </div>
          <DialogFooter>
            <DialogClose asChild>
              <Button type="button" variant="outline">
                キャンセル
              </Button>
            </DialogClose>
            <Button type="button" onClick={saveSettings}>
              {models.loaded_model_id === selectedModelId ? "保存して再ロード" : "保存"}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <Dialog open={resetIntent !== null} onOpenChange={(open) => !open && setResetIntent(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>
              {resetIntent === "new" ? "新しいチャットを開始しますか？" : "履歴をクリアしますか？"}
            </DialogTitle>
            <DialogDescription>
              現在の会話履歴はこの画面から消え、以後モデルへ送信されません。
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <DialogClose asChild>
              <Button type="button" variant="outline">
                キャンセル
              </Button>
            </DialogClose>
            <Button
              type="button"
              variant="destructive"
              onClick={() => resetIntent && resetChat(resetIntent)}
            >
              {resetIntent === "new" ? "新しく開始" : "クリア"}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </main>
  );
}
