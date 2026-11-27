// Simulated answers for the small windows (HUD, pastille, carnet, panneau). Modes, settings and
// dictations come from modes.ts, reglages.ts and dictees.ts.
// Invented and neutral; each window's other states are sent as events by
// tests/visual/fenetres.spec.ts.
import type {
  ApiError,
  HudState,
  NotebookLine,
  PastilleState,
} from "@/bindings";

/** Listening in the "Message" mode, started 12 s before the page loads. */
export const hudState = (): HudState => ({
  phase: { state: "listening", locked: false },
  mode_name: "Message",
  mode_id: "00000002-0000-4000-8000-000000000000",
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

/** What a stub of the contract still answers. */
export const pasEncore = (commande: string) => () => {
  throw {
    code: "not_implemented",
    message: `${commande} is not implemented yet`,
  } satisfies ApiError;
};
