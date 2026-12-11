import type { TFunction } from "i18next";
import { phraseErreur } from "@/lib/erreurs";

/**
 * What a failed command says: the sentence of its code, worded for the
 * meetings where this screen has one. Rust's English message stays in the
 * console.
 */
export const libelleErreur = (
  _t: TFunction<"reunions">,
  e: { code: string; message: string },
): string => phraseErreur(e, "reunions");
