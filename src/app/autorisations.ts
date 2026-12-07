import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  commands,
  type Access,
  type MacPermission,
  type MacPermissions,
} from "@/bindings";

/** The two without which dictation does nothing. */
export const necessaires = (p: MacPermissions) =>
  p.microphone === "granted" && p.accessibility === "granted";

/** One read a second while the screen is up: System Settings answers out of sight. */
const RYTHME_MS = 1000;

export interface AutorisationsMac {
  etat: MacPermissions | null;
  /** The first read failed: the screen says so and lets the user through. */
  echec: boolean;
  /** Accessibility was asked once: the next click opens System Settings. */
  accessibiliteDemandee: boolean;
  demander: (permission: MacPermission) => Promise<void>;
}

/**
 * Reads the three macOS permissions, then again every second and whenever
 * the window comes back to the front, while `actif`. `demander` shows the
 * system's prompt the first time, System Settings after that.
 */
export const useAutorisationsMac = (
  actif: boolean,
  onErreur: (message: string) => void,
): AutorisationsMac => {
  const [etat, setEtat] = useState<MacPermissions | null>(null);
  const [echec, setEchec] = useState(false);
  const [accessibiliteDemandee, setAccessibiliteDemandee] = useState(false);
  const erreur = useRef(onErreur);
  erreur.current = onErreur;

  const lire = useCallback(async () => {
    try {
      setEtat(await commands.getMacosPermissions());
      setEchec(false);
    } catch (e) {
      console.error("macOS permissions could not be read:", e);
      setEchec(true);
    }
  }, []);

  useEffect(() => {
    if (!actif) return;
    void lire();
    const minuterie = setInterval(() => void lire(), RYTHME_MS);
    const ecoute = getCurrentWindow().onFocusChanged(({ payload }) => {
      if (payload) void lire();
    });
    return () => {
      clearInterval(minuterie);
      ecoute.then((arreter) => arreter()).catch(() => undefined);
    };
  }, [actif, lire]);

  const demander = useCallback(
    async (permission: MacPermission) => {
      const reponse =
        permission === "accessibility" && accessibiliteDemandee
          ? await commands.openMacosPrivacySettings(permission)
          : await commands.requestMacosPermission(permission);
      if (permission === "accessibility") setAccessibiliteDemandee(true);
      if (reponse.status === "error") erreur.current(reponse.error.message);
      await lire();
    },
    [accessibiliteDemandee, lire],
  );

  return { etat, echec, accessibiliteDemandee, demander };
};

export type { Access };
