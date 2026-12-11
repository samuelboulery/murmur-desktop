// What the four small windows share: typed event subscriptions, command
// failures turned into a readable sentence, the platform, the tick of a clock.
import { useEffect, useRef, useState } from "react";
import { platform } from "@tauri-apps/plugin-os";
import type { TFunction } from "i18next";
import type { ApiError, ApiErrorCode } from "@/bindings";

/** A typed event of `@/bindings` (`events.hudState`). */
interface Evenement<T> {
  listen: (cb: (e: { payload: T }) => void) => Promise<() => void>;
}

/**
 * Follows a typed event while the component is mounted. `events.x` is a new
 * proxy at each read: subscribed once, the latest callback called.
 */
export const useEvenement = <T,>(
  evenement: Evenement<T>,
  surRecu: (payload: T) => void,
) => {
  const rappel = useRef(surRecu);
  rappel.current = surRecu;
  const source = useRef(evenement);
  useEffect(() => {
    let fini = false;
    let retirer: (() => void) | undefined;
    source.current
      .listen((e) => rappel.current(e.payload))
      .then((r) => (fini ? r() : (retirer = r)))
      .catch((erreur: unknown) =>
        console.error("fenetres: event subscription failed", erreur),
      );
    return () => {
      fini = true;
      retirer?.();
    };
  }, []);
};

export type Resultat<T> =
  { status: "ok"; data: T } | { status: "error"; error: ApiError | string };

const CODES: readonly ApiErrorCode[] = [
  "not_implemented",
  "not_found",
  "invalid_input",
  "busy",
  "no_text_model",
  "no_transcription_model",
  "missing_model",
  "missing_tool",
  "permission_denied",
  "unsupported",
  "cancelled",
  "io",
  "network",
  "internal",
];

/** The sentence a failed command shows: its code translated, never swallowed. */
export const phraseEchec = (
  t: TFunction<"fenetres">,
  erreur: ApiError | string,
): string => {
  // Rust's own words are English and for the log: never shown.
  if (typeof erreur === "string") return t("erreurs.internal");
  return CODES.includes(erreur.code)
    ? t(`erreurs.${erreur.code}`)
    : t("erreurs.internal");
};

/**
 * Runs a command; resolves to its data (null for a command that returns
 * nothing), or to undefined after logging the failure with its context and
 * handing it to `surEchec`.
 */
export const executer = async <T,>(
  nom: string,
  appel: Promise<Resultat<T>>,
  surEchec: (erreur: ApiError | string) => void,
): Promise<T | undefined> => {
  try {
    const r = await appel;
    if (r.status === "ok") return r.data;
    console.error(`fenetres: ${nom} failed`, r.error);
    surEchec(r.error);
  } catch (erreur) {
    console.error(`fenetres: ${nom} threw`, erreur);
    surEchec({ code: "internal", message: String(erreur) });
  }
  return undefined;
};

/** The Mac writes its shortcuts with symbols, Windows with names. */
export const estMac = (): boolean => {
  try {
    return platform() === "macos";
  } catch (erreur) {
    console.error("fenetres: platform unknown", erreur);
    return false;
  }
};

/** `Date.now()`, refreshed every second while `actif`: a clock that ticks. */
export const useMaintenant = (actif: boolean): number => {
  const [maintenant, setMaintenant] = useState(() => Date.now());
  useEffect(() => {
    if (!actif) return;
    setMaintenant(Date.now());
    const minuteur = setInterval(() => setMaintenant(Date.now()), 1000);
    return () => clearInterval(minuteur);
  }, [actif]);
  return maintenant;
};
