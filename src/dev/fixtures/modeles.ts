import type {
  AuxModel,
  EngineState,
  KnownPerson,
  LocalTextModel,
  ModelInfo,
  TextModelStatus,
} from "@/bindings";

const model = (
  id: string,
  name: string,
  size_mb: number,
  downloaded: boolean,
  recommended = false,
  languages = ["fr", "en"],
): ModelInfo => ({
  id,
  name,
  description: "",
  filename: `${id}.gguf`,
  // The repo of the real catalog (@handy-computer/models): onboarding joins on it.
  source: {
    HuggingFace: { repo_id: `handy-computer/${id}-gguf`, revision: "main" },
  },
  size_mb,
  is_downloaded: downloaded,
  is_downloading: false,
  partial_size: 0,
  accuracy_score: 0.8,
  speed_score: 0.7,
  supports_translation: false,
  is_recommended: recommended,
  supported_languages: languages,
  supports_language_selection: true,
  is_custom: false,
  supports_streaming: false,
  supports_language_detection: true,
});

/** Ids from the real catalog, sizes invented. */
const catalogue = [
  ["canary-1b-v2", "Canary 1B v2", 1400, true],
  ["canary-180m-flash", "Canary 180M Flash", 300, false],
  ["whisper-medium", "Whisper Medium", 1500, false],
  ["cohere-transcribe-03-2026", "Cohere Transcribe", 2100, false],
  ["Voxtral-Mini-4B-Realtime-2602", "Voxtral Mini 4B Realtime", 4300, false],
  ["whisper-small", "Whisper Small", 480, false],
  ["parakeet-unified-en-0.6b", "Parakeet Unified English 0.6B", 700, false],
] as const;

/** Recommended by the catalog; the second one hears English only. */
const RECOMMANDES: string[] = ["canary-1b-v2", "parakeet-unified-en-0.6b"];

/** `?accueil`: a first launch, nothing on disk yet. */
export const premierLancement = () =>
  typeof location !== "undefined" && location.search.includes("accueil");

/** Models finished downloading since the page loaded (the mock's own state). */
const telecharges = new Set<string>();
export const marquerTelecharge = (id: string) => telecharges.add(id);
export const oublierTelecharge = (id: string) => telecharges.delete(id);

/** `?plateforme=macos`: the speech recognition of macOS, built in. */
const reconnaissanceMacos = (): ModelInfo[] =>
  typeof location !== "undefined" &&
  new URLSearchParams(location.search).get("plateforme") === "macos"
    ? [
        {
          ...model("apple-speech", "macOS speech recognition", 0, true),
          filename: "klythi-native://apple-speech",
          source: "System",
          supports_language_detection: false,
        },
      ]
    : [];

export const modelesSimules = (): ModelInfo[] => [
  ...catalogue.map(([id, nom, taille, base]) =>
    model(
      id,
      nom,
      taille,
      (base && !premierLancement()) || telecharges.has(id),
      RECOMMANDES.includes(id),
      id === "parakeet-unified-en-0.6b" ? ["en"] : undefined,
    ),
  ),
  ...reconnaissanceMacos(),
];

export const MODELE_COURANT = "canary-1b-v2";

/**
 * `get_engine_state`: no model at a first launch (`?accueil`), a load that
 * failed under `?moteur=echec`, otherwise ready with the current model.
 */
export const engineState = (): EngineState => {
  if (premierLancement())
    return { status: { state: "missing" }, model_name: null };
  if (location.search.includes("moteur=echec")) {
    return {
      status: { state: "failed", message: "Failed to load the model file" },
      model_name: "Canary 1B v2",
    };
  }
  return { status: { state: "ready" }, model_name: "Canary 1B v2" };
};

export const localTextModels: LocalTextModel[] = [
  {
    id: "gemma-4-E2B-it-Q4_0.gguf",
    label: "Gemma 4 E2B",
    size_bytes: 3_100_000_000,
    installed: true,
    downloading: false,
    selected: true,
  },
  {
    id: "Qwen3-1.7B-Q4_K_M.gguf",
    label: "Qwen3 1,7B",
    size_bytes: 1_100_000_000,
    installed: false,
    downloading: false,
    selected: false,
  },
  {
    id: "gemma-4-E4B-it-Q4_0.gguf",
    label: "Gemma 4 E4B",
    size_bytes: 5_000_000_000,
    installed: false,
    downloading: false,
    selected: false,
  },
];

export const textModelStatus: TextModelStatus = {
  source: "local",
  model: "Gemma 4 E2B",
  problem: null,
  server: { state: "stopped" },
};

export const auxModels: AuxModel[] = [
  {
    id: "model.onnx",
    label: "Segmentation des voix (pyannote 3.0)",
    size_bytes: 5_992_913,
    installed: false,
    downloading: false,
  },
  {
    id: "campplus.onnx",
    label: "Empreinte des voix (CAM++)",
    size_bytes: 29_596_979,
    installed: false,
    downloading: false,
  },
];

export const knownPeople: KnownPerson[] = [
  { name: "Camille", samples: 3, last_heard: "2026-11-20T09:00:00Z" },
];
