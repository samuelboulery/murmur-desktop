// Simulated answers for the small windows (HUD, pastille, carnet, panneau).
// Invented and neutral; each window's other states are sent as events by
// tests/visual/fenetres.spec.ts.
import type {
  ApiError,
  Dictation,
  DictationPage,
  HudState,
  Mode,
  MurmurSettings,
  NotebookLine,
  PastilleState,
} from "@/bindings";

const id = (n: number) => `0000000${n}-0000-4000-8000-000000000000`;

/** The four shipped modes, with the Mac's ids. */
export const modes: Mode[] = [
  {
    id: id(1),
    name: "Voix brute",
    icon: "mic",
    tint: "gray",
    processing: "raw",
  },
  {
    id: id(2),
    name: "Message",
    icon: "message",
    tint: "blue",
    processing: "message",
  },
  {
    id: id(3),
    name: "Courriel",
    icon: "mail",
    tint: "indigo",
    processing: "email",
  },
  { id: id(4), name: "Note", icon: "note", tint: "orange", processing: "note" },
];

export const murmurSettings: MurmurSettings = {
  modes,
  active_mode_id: id(2),
  dictation: {
    next_mode_shortcut: "ctrl+alt+m",
    keep_history: true,
    history_days: 0,
    trash_days: 30,
  },
  meeting: {
    detect_calls: true,
    process_after_stop: true,
    pastille_anchor: "auto",
    recognize_voices: true,
    summary_instructions: "",
    always_record_apps: [],
    never_record_apps: [],
    marker_shortcut: "alt+m",
    notebook_shortcut: "alt+n",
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

/** Listening in the "Message" mode, started 12 s before the page loads. */
export const hudState = (): HudState => ({
  phase: { state: "listening", locked: false },
  mode_name: "Message",
  preview: null,
  mode_list: false,
  listening_since_ms: Date.now() - 12_000,
  audio_ms: null,
});

/** A meeting with the microphone, recording for 12:47. */
export const pastilleState: PastilleState = {
  shape: { shape: "recording" },
  elapsed_secs: 767,
  mic_level: 0.42,
  others_level: 0.7,
  notebook_open: false,
  collapsed: false,
};

export const notebook: NotebookLine[] = [
  { id: 1, position_ms: 65_000, text: "Tour de table rapide" },
  { id: 2, position_ms: 312_000, text: null },
  {
    id: 3,
    position_ms: 498_000,
    text: "Revoir le calendrier du projet avant la fin du mois",
  },
];

let prochaineNote = 10;
/** `add_meeting_note`: the text at 12:47; an empty one is refused, as Rust does. */
export const ajouterNote = (texte: unknown): NotebookLine => {
  if (typeof texte !== "string" || !texte.trim()) {
    throw { code: "invalid_input", message: "empty note" } satisfies ApiError;
  }
  return { id: prochaineNote++, position_ms: 767_000, text: texte.trim() };
};

const derniere: Dictation = {
  id: 42,
  text: "Je confirme le rendez-vous de jeudi à dix heures.\nPensez à apporter le dossier imprimé.",
  raw_text: null,
  timestamp: 1_764_234_000,
  app_name: "Bloc-notes",
  app_id: "notepad.exe",
  mode_name: "Message",
  language: "fr",
  audio_ms: 6_400,
  audio_file: null,
  deleted_at: null,
};

export const dernieresDictees: DictationPage = {
  entries: [derniere],
  next_cursor: null,
  total: 1,
};

/** What a stub of the contract still answers. */
export const pasEncore = (commande: string) => () => {
  throw {
    code: "not_implemented",
    message: `${commande} is not implemented yet`,
  } satisfies ApiError;
};
