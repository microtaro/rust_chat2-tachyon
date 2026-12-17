export type ChatRole = "user" | "assistant";

export type ChatMessage = {
  id: string;
  role: ChatRole;
  content: string;
  image_data_url?: string;
  image_name?: string;
};

export type ChatHistoryMessage = Pick<ChatMessage, "role" | "content" | "image_data_url">;

export type ChatResponse = { message: string };
export type ErrorEnvelope = { error: { code: string; message: string } };

export type MtpMode = "companion" | "embedded";
export type ModelInfo = {
  id: string;
  name: string;
  size_bytes: number;
  mtp_mode: MtpMode | null;
  supports_vision: boolean;
  context_length: number | null;
};
export type ModelsResponse = {
  models: ModelInfo[];
  loaded_model_id: string | null;
  loaded_context_size: number | null;
  loaded_threads: number | null;
  loaded_reasoning_budget: number | null;
  loaded_spec_draft_n_max: number | null;
  loaded_spec_draft_n_min: number | null;
  loaded_spec_draft_p_split: number | null;
  loaded_spec_draft_p_min: number | null;
  system: {
    logical_threads: number;
    physical_cores: number | null;
    recommended_threads: number;
  };
};

export type SamplingSettings = {
  temperature: number;
  top_p: number;
  top_k: number;
  repeat_penalty: number;
};

export type ModelLoadProgress = {
  loading: boolean;
  stages: string[];
  current: string | null;
  value: number;
};
