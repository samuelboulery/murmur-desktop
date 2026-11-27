import type { ModelInfo } from "@/bindings";

const model = (
  id: string,
  name: string,
  size_mb: number,
  downloaded: boolean,
): ModelInfo => ({
  id,
  name,
  description: "",
  filename: `${id}.gguf`,
  source: { HuggingFace: { repo_id: `exemple/${id}`, revision: "main" } },
  size_mb,
  is_downloaded: downloaded,
  is_downloading: false,
  partial_size: 0,
  accuracy_score: 0.8,
  speed_score: 0.7,
  supports_translation: false,
  is_recommended: downloaded,
  supported_languages: ["fr", "en"],
  supports_language_selection: true,
  is_custom: false,
  supports_streaming: false,
  supports_language_detection: true,
});

/** Model ids from the real catalog (@handy-computer/models), sizes invented. */
export const models: ModelInfo[] = [
  model("parakeet-tdt-0.6b-v3", "Parakeet V3", 640, true),
  model("whisper-small", "Whisper Small", 480, false),
  model("whisper-large-v3-turbo", "Whisper Turbo", 1600, false),
];
