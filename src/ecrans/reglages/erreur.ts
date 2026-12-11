import type { TFunction } from "i18next";
import type { ApiError } from "@/bindings";

/** What a command returns on failure: a coded error, or a bare string (older commands). */
export type ErreurCommande = ApiError | string;

/**
 * The text of a failed command: the translated sentence of its code. The
 * backend's English detail stays in the console. `t` is the `t` of a
 * namespace that holds an `erreurs` block (reglages, modeles).
 */
export const libelleErreur = (t: TFunction, erreur: unknown): string => {
  if (erreur && typeof erreur === "object" && "code" in erreur) {
    const { code } = erreur as ApiError;
    return t(`erreurs.${code}`, { defaultValue: t("erreurs.internal") });
  }
  return t("erreurs.internal");
};
