import type { TFunction } from "i18next";
import type { ApiError } from "@/bindings";

/** What a command returns on failure: a coded error, or a bare string (older commands). */
export type ErreurCommande = ApiError | string;

/**
 * The text of a failed command: the translated sentence of its code, then the
 * English detail of the backend when there is one. `t` is the `t` of a
 * namespace that holds an `erreurs` block (reglages, modeles).
 */
export const libelleErreur = (t: TFunction, erreur: unknown): string => {
  if (typeof erreur === "string") return erreur;
  if (erreur && typeof erreur === "object" && "code" in erreur) {
    const { code, message } = erreur as ApiError;
    const phrase = t(`erreurs.${code}`, {
      defaultValue: t("erreurs.internal"),
    });
    return message ? `${phrase} (${message})` : phrase;
  }
  return t("erreurs.internal");
};
