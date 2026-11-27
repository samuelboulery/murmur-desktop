// Pure rules of the small windows, ported from the Swift app and checked by
// tests/visual/fenetres.spec.ts. No Tauri, no React: types only.
import type { MeetingStep, NotebookLine } from "@/bindings";

/** "0:12", then "1:33:12" past an hour (Fenetre.swift, VueFenetre.horloge; VueFichiers.minutes). */
export const horloge = (secondes: number): string => {
  const s = Math.max(0, Math.round(secondes));
  const deux = (n: number) => String(n).padStart(2, "0");
  return s >= 3600
    ? `${Math.floor(s / 3600)}:${deux(Math.floor(s / 60) % 60)}:${deux(s % 60)}`
    : `${Math.floor(s / 60)}:${deux(s % 60)}`;
};

/** A message worded in two parts: the lead sentence, then the rest (Fenetre.swift, VueFenetre.scinder). */
export const scinder = (message: string): { titre: string; detail: string } => {
  const coupe = message.indexOf(". ");
  if (coupe < 0) return { titre: message, detail: "" };
  return {
    titre: message.slice(0, coupe + 1),
    detail: message.slice(coupe + 2),
  };
};

/** Words of a text, split on white space (Fenetre.swift, VueFenetre.mots). */
export const mots = (texte: string): number =>
  texte.split(/\s+/).filter(Boolean).length;

/** Bell of the 22 bars of the gauge, their height ceiling in px (Fenetre.swift, VueFenetre.cloche). */
export const CLOCHE = [
  3, 5.5, 7, 8.2, 9.2, 10.1, 10.8, 11.4, 11.8, 12.1, 12.3, 12.3, 12.1, 11.8,
  11.4, 10.8, 10.1, 9.2, 8.2, 7, 5.5, 3,
] as const;

/**
 * Slides the wave one notch and sets the level received on the right: the
 * wave crosses the gauge instead of beating as one (Fenetre.swift,
 * ModeleFenetre.pousser). Levels are kept between 0 and 1.
 */
export const pousser = (onde: readonly number[], niveau: number): number[] => {
  const n = Math.min(Math.max(niveau, 0), 1);
  if (onde.length !== CLOCHE.length) return CLOCHE.map(() => n);
  return [...onde.slice(1), n];
};

/** Height of a bar: the bell is the ceiling, rest keeps 16 % (Fenetre.swift, jaugeOnde). */
export const hauteurBarre = (plafond: number, v: number): number =>
  Math.max(2, plafond * (0.16 + 0.84 * v));

/** Bars lit by the still gauge of reduced motion (Fenetre.swift, jaugeFixe). */
export const barresAllumees = (niveau: number): number =>
  Math.round(Math.min(Math.max(niveau, 0), 1) * CLOCHE.length);

/**
 * Notes and markers in time order; at one position the marker comes first
 * (Carnet.swift, LigneCarnet.lignes).
 */
export const trierCarnet = (lignes: readonly NotebookLine[]): NotebookLine[] =>
  lignes
    .map((ligne, rang) => ({ ligne, rang }))
    .sort(
      (a, b) =>
        a.ligne.position_ms - b.ligne.position_ms ||
        Number(a.ligne.text !== null) - Number(b.ligne.text !== null) ||
        a.rang - b.rang,
    )
    .map(({ ligne }) => ligne);

/**
 * What the pastille says after the stop: "Transcription 42 %" while the
 * tracks are transcribed, then "Compte rendu…" (Pastille.swift,
 * ContenuPastille.preparation). Null: the report step.
 */
export const pourcentPreparation = (step: MeetingStep): number | null =>
  step.state === "transcribing"
    ? Math.round(Math.min(Math.max(step.percent, 0), 100))
    : null;

/**
 * A dictation on one line, for the panel's excerpt (PanneauMenu.swift,
 * VueMenu.aPlat).
 */
export const aPlat = (texte: string): string =>
  texte.split(/\r?\n/).join(" ").trim();

/**
 * Lead sentence of an engine error, without paths, at most 160 characters
 * (VuePrincipale.swift, VueDictees.phraseErreur).
 */
export const phraseErreur = (message: string): string => {
  let t = message.replace(/ \(\/[^)]*\)/g, "");
  const fin = t.indexOf(". ");
  if (fin >= 0) t = t.slice(0, fin + 1);
  return t.length > 160 ? `${t.slice(0, 159).trim()}…` : t;
};

/**
 * Side of the 560 px window the capsule keeps to: against the screen edge of
 * its anchor, to grow towards the middle (Pastille.swift, AncrePastille.alignement).
 */
export const alignementPastille = (
  ancre: string | null | undefined,
): "debut" | "centre" | "fin" =>
  ancre?.endsWith("_left")
    ? "debut"
    : ancre?.endsWith("_right")
      ? "fin"
      : "centre";

/**
 * A Handy binding ("ctrl+alt+m") as the app writes it: "Ctrl+Alt+M" on
 * Windows, "⌃⌥M" on macOS, so `Touches` draws it key by key.
 */
export const libelleRaccourci = (
  binding: string | null | undefined,
  macos: boolean,
): string | null => {
  if (!binding) return null;
  const symboles: Record<string, string> = {
    ctrl: "⌃",
    control: "⌃",
    alt: "⌥",
    option: "⌥",
    shift: "⇧",
    meta: "⌘",
    command: "⌘",
    cmd: "⌘",
    super: "⌘",
  };
  const noms: Record<string, string> = {
    ctrl: "Ctrl",
    control: "Ctrl",
    alt: "Alt",
    option: "Alt",
    shift: "Maj",
    meta: "Win",
    super: "Win",
    win: "Win",
    space: "Espace",
  };
  const parties = binding
    .split("+")
    .map((p) => p.trim().toLowerCase())
    .filter(Boolean);
  const nom = (p: string) => {
    const base = p.replace(/_(left|right)$/, "");
    if (noms[base]) return noms[base];
    return base.length === 1
      ? base.toUpperCase()
      : base[0].toUpperCase() + base.slice(1);
  };
  if (!macos) return parties.map(nom).join("+");
  const mods = parties.filter((p) => symboles[p.replace(/_(left|right)$/, "")]);
  const touches = parties.filter((p) => !mods.includes(p));
  return (
    mods.map((p) => symboles[p.replace(/_(left|right)$/, "")]).join("") +
    touches.map(nom).join("")
  );
};
