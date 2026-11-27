import { create } from "zustand";
import type { Symbole } from "@/ui";

/** The six sections of the main window, in sidebar order. */
export const RUBRIQUES = [
  "dictees",
  "modes",
  "transcriptions",
  "reunions",
  "reglages",
  "modeles",
] as const;
export type Rubrique = (typeof RUBRIQUES)[number];

/** Drawn icon of each section, as on the Mac. */
export const SYMBOLES_RUBRIQUES: Record<Rubrique, Symbole> = {
  dictees: "waveform",
  modes: "wand.and.sparkles",
  transcriptions: "doc.text",
  reunions: "person.2",
  reglages: "gearshape",
  modeles: "cpu",
};

interface Navigation {
  rubrique: Rubrique;
  /**
   * Id of the item open in the current section (a meeting, a transcription,
   * a settings section), or null for the section's list.
   */
  element: string | null;
  /** Shows a section, on its list or straight on one of its items. */
  aller: (rubrique: Rubrique, element?: string | null) => void;
  /** Opens an item of the current section. */
  ouvrir: (element: string) => void;
  /** Back to the list of the current section. */
  fermer: () => void;
}

export const useNavigation = create<Navigation>()((set) => ({
  rubrique: "dictees",
  element: null,
  aller: (rubrique, element = null) => set({ rubrique, element }),
  ouvrir: (element) => set({ element }),
  fermer: () => set({ element: null }),
}));
