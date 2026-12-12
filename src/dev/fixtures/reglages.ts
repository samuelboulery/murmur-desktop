import type {
  AppSettings,
  KlythiSettings,
  ReplacementsImport,
  ShortcutBinding,
  SummaryTemplate,
} from "@/bindings";

const binding = (
  id: string,
  name: string,
  current: string,
): ShortcutBinding => ({
  id,
  name,
  description: "",
  default_binding: current,
  current_binding: current,
});

/** A user who finished onboarding, on Windows, with a downloaded model. */
export const settings: AppSettings = {
  onboarding_completed: true,
  selected_model: "canary-1b-v2",
  selected_language: "fr",
  spoken_languages: ["fr", "en"],
  // `?langue=en` shows the interface in English, as on a Mac set to English.
  app_language: new URLSearchParams(location.search).get("langue") ?? "fr",
  bindings: {
    transcribe: binding("transcribe", "Transcribe", "ctrl+space"),
    cancel: binding("cancel", "Cancel", "escape"),
  },
  shortcut_activation: "push_to_talk",
  audio_feedback: true,
  audio_feedback_volume: 0.5,
  sound_theme: "marimba",
  start_hidden: false,
  autostart_enabled: false,
  always_on_microphone: false,
  selected_microphone: null,
  selected_output_device: null,
  translate_to_english: false,
  overlay_position: "bottom",
  debug_mode: false,
  log_level: "info",
  custom_words: [],
  text_replacements: [],
  meeting_auto_summary: true,
  model_unload_timeout: "min_5",
  history_limit: 500,
  recording_retention_period: "preserve_limit",
  paste_method: "ctrl_v",
  clipboard_handling: "dont_modify",
  auto_submit: false,
  post_process_enabled: false,
  post_process_provider_id: "openai",
  post_process_providers: [
    {
      id: "openai",
      label: "OpenAI",
      base_url: "https://api.openai.com/v1",
    },
    {
      id: "custom",
      label: "Personnalisé",
      base_url: "http://localhost:8080/v1",
      allow_base_url_edit: true,
    },
  ],
  post_process_prompts: [],
  post_process_selected_prompt_id: null,
  mute_while_recording: false,
  append_trailing_space: true,
  experimental_enabled: false,
};

/** klythi's own settings, as a Windows user who changed nothing. */
export const klythiSettings: KlythiSettings = {
  modes: [],
  active_mode_id: null,
  dictation: {
    next_mode_shortcut: "ctrl+alt+m",
    keep_history: true,
    history_days: 0,
    trash_days: 30,
  },
  meeting: {
    detect_calls: false,
    process_after_stop: true,
    pastille_anchor: "auto",
    recognize_voices: true,
    summary_instructions: "",
    always_record_apps: [],
    never_record_apps: [],
    marker_shortcut: null,
    notebook_shortcut: null,
    carnet_frame: null,
  },
  text_model: {
    source: "local",
    local_model: "gemma-4-E2B-it-Q4_0.gguf",
    ollama_url: "http://127.0.0.1:11434",
    ollama_model: "",
  },
  files: {
    language: null,
    auto_cleanup: false,
    auto_export: false,
    auto_export_formats: ["txt"],
    auto_export_dir: null,
    export_options: {
      timestamps: false,
      end_time: false,
      milliseconds: false,
      chars_per_line: 0,
      multiple_lines: true,
      template: "[{debut}] {texte}",
      favorites_only: false,
      with_words: false,
    },
  },
};

export const summaryTemplates: SummaryTemplate[] = [
  { id: "decisions", name: "Décisions et actions", parts: [] },
  { id: "general", name: "Résumé général", parts: [] },
  { id: "equipe", name: "Point d'équipe", parts: [] },
  { id: "perso", name: "Personnalisé", parts: [] },
];

/** The settings, or those of a first launch with `?accueil`. */
export const reglagesSimules = (): AppSettings =>
  typeof location !== "undefined" && location.search.includes("accueil")
    ? { ...settings, onboarding_completed: false }
    : { ...settings };

/** A simulated import: two neutral rules join the list, one line is left out. */
export const importerRemplacementsSimule = (): ReplacementsImport => {
  settings.text_replacements = [
    ...(settings.text_replacements ?? []),
    { from: "alpha", to: "Alpha" },
    { from: "beta", to: "Beta" },
  ];
  return { added: 2, ignored: 1 };
};
