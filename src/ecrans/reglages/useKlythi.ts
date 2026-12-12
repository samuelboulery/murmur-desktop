import { useEffect } from "react";
import { create } from "zustand";
import { commands, events, type KlythiSettings } from "@/bindings";
import type { ErreurCommande } from "./erreur";

interface Etat {
  reglages: KlythiSettings | null;
  /** The last refusal or failure of a read or a write, until the next success. */
  erreur: ErreurCommande | null;
  charger: () => Promise<void>;
  /**
   * Writes the whole settings after `changer` edited a copy. The screen shows
   * the new value at once; the backend's answer (as kept) replaces it, and a
   * refusal puts the old one back and sets `erreur`.
   */
  modifier: (changer: (copie: KlythiSettings) => void) => Promise<void>;
}

let ecoute = false;

export const useKlythiStore = create<Etat>()((set, get) => ({
  reglages: null,
  erreur: null,
  charger: async () => {
    try {
      const r = await commands.getKlythiSettings();
      if (r.status === "ok") set({ reglages: r.data, erreur: null });
      else set({ erreur: r.error });
    } catch (e) {
      console.error("get_klythi_settings failed:", e);
      set({ erreur: String(e) });
    }
  },
  modifier: async (changer) => {
    const avant = get().reglages;
    if (!avant) return;
    const copie = structuredClone(avant);
    changer(copie);
    set({ reglages: copie });
    try {
      const r = await commands.setKlythiSettings(copie);
      if (r.status === "ok") set({ reglages: r.data, erreur: null });
      else {
        console.error("set_klythi_settings refused:", r.error);
        set({ reglages: avant, erreur: r.error });
      }
    } catch (e) {
      console.error("set_klythi_settings failed:", e);
      set({ reglages: avant, erreur: String(e) });
    }
  },
}));

/**
 * klythi's own settings, read once and kept in step with the backend
 * (`KlythiSettingsChanged`). Shared by Settings and Models.
 */
export const useKlythi = () => {
  const reglages = useKlythiStore((s) => s.reglages);
  const erreur = useKlythiStore((s) => s.erreur);
  const modifier = useKlythiStore((s) => s.modifier);
  useEffect(() => {
    void useKlythiStore.getState().charger();
    if (ecoute) return;
    ecoute = true;
    events.klythiSettingsChanged
      .listen((e) => useKlythiStore.setState({ reglages: e.payload.settings }))
      .catch((err) => {
        ecoute = false;
        console.error("klythi-settings-changed listener failed:", err);
      });
  }, []);
  return { reglages, erreur, modifier };
};
