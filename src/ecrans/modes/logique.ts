// Pure logic of the Modes screen. No React and no Tauri: `node modes.test.ts`.
import type { Mode, ModeDraft, ModeProcessing } from "@/bindings";

/** Rust's `MAX_MODES` and `MAX_MODE_INSTRUCTIONS` (Mode.maximum and maximumInstructions on the Mac). */
export const MAX_MODES = 50;
export const MAX_INSTRUCTIONS = 2_000;
/** Time the text model has before the raw text is pasted (Modes.budget on the Mac, 20 s per the contract). */
export const BUDGET_SECONDES = 20;

/** Processing in the Mac's picker order (Traitement.allCases). */
export const TRAITEMENTS: ModeProcessing[] = [
  "raw",
  "cleanup",
  "message",
  "email",
  "note",
  "custom",
  "instruction",
];

/**
 * Icon keys a mode can carry, with the drawn symbol of each (the Mac's
 * `EditeurMode.symboles`). Rust ships `mic`, `message`, `mail` and `note`.
 */
export const ICONES = {
  wand: "wand.and.sparkles",
  mic: "mic",
  message: "bubble.left",
  mail: "envelope",
  note: "note.text",
  append: "text.append",
  doc: "doc.text",
  terminal: "terminal",
  people: "person.2",
  brain: "brain",
  list: "list.bullet",
  globe: "globe",
} as const;
export type CleIcone = keyof typeof ICONES;
export const CLES_ICONES = Object.keys(ICONES) as CleIcone[];

/** Unknown keys show the default icon, as Rust says (`default_icon`). */
export const symboleDe = (cle: string) => ICONES[cle as CleIcone] ?? ICONES.mic;

/** The tints the interface draws: the Mac's, less red and pink (no red in the art direction). */
export const TEINTES = [
  "gray",
  "blue",
  "indigo",
  "orange",
  "green",
  "purple",
  "teal",
] as const;
export type Teinte = (typeof TEINTES)[number];

/** An unknown tint reads blue, as `Themes.teinte` does. */
export const teinteDe = (nom: string): Teinte =>
  (TEINTES as readonly string[]).includes(nom) ? (nom as Teinte) : "blue";

/** The mode a new "Add a mode" creates (VueModes.ajouter). */
export const nouveauMode = (nom: string): ModeDraft => ({
  name: nom,
  icon: "wand",
  tint: "blue",
  processing: "cleanup",
  instructions: "",
  apps: [],
  context: false,
  shortcut: null,
});

/** The copy of a mode: no app (one app activates one mode) and no shortcut. */
export const copieDe = (mode: Mode, nom: string): ModeDraft => ({
  name: nom,
  icon: mode.icon ?? "mic",
  tint: mode.tint ?? "blue",
  processing: mode.processing ?? "raw",
  instructions: mode.instructions ?? "",
  apps: [],
  context: mode.context ?? false,
  shortcut: null,
});

/** The ids with `id` moved by `pas` places; unchanged at an end of the list. */
export const deplacer = (ids: string[], id: string, pas: -1 | 1): string[] => {
  const i = ids.indexOf(id);
  const j = i + pas;
  if (i < 0 || j < 0 || j >= ids.length) return ids;
  const suite = [...ids];
  [suite[i], suite[j]] = [suite[j], suite[i]];
  return suite;
};

const memes = (a: readonly string[], b: readonly string[]) =>
  a.length === b.length && a.every((x, i) => x === b[i]);

/** Whether two versions of a mode say the same thing (absent fields read as their default). */
export const egaux = (a: Mode, b: Mode) =>
  a.name === b.name &&
  (a.icon ?? "mic") === (b.icon ?? "mic") &&
  (a.tint ?? "blue") === (b.tint ?? "blue") &&
  (a.processing ?? "raw") === (b.processing ?? "raw") &&
  (a.instructions ?? "") === (b.instructions ?? "") &&
  memes(a.apps ?? [], b.apps ?? []) &&
  (a.context ?? false) === (b.context ?? false) &&
  (a.shortcut ?? null) === (b.shortcut ?? null);

/**
 * "Message, 2 apps": the processing, then what switches the mode on. The
 * processing is not repeated when it is already the mode's name (VueModes.resume).
 */
export const resume = (
  mode: Mode,
  mots: {
    traitement: string;
    apps: (n: number) => string;
    raccourci: (touches: string) => string;
  },
): string => {
  const parties: string[] = [];
  if (mots.traitement.toLowerCase() !== mode.name.toLowerCase())
    parties.push(mots.traitement);
  const apps = mode.apps ?? [];
  if (apps.length > 0) parties.push(mots.apps(apps.length));
  if (mode.shortcut) parties.push(mots.raccourci(mode.shortcut));
  if (parties.length === 0) parties.push(mots.traitement);
  return parties.join(", ");
};

/** Modes of the running apps not yet tied to the mode, by name. */
export const appsProposees = <T extends { id: string; name: string }>(
  ouvertes: T[],
  deja: string[],
): T[] =>
  ouvertes
    .filter((a) => !deja.includes(a.id))
    .sort((a, b) => a.name.localeCompare(b.name));
