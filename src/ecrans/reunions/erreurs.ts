import type { TFunction } from "i18next";
import { CODES_CONNUS } from "./appel";

/**
 * What a failed command says: a sentence of ours for the codes the screen
 * knows, then Rust's own English message as the detail.
 */
export const libelleErreur = (
  t: TFunction<"reunions">,
  e: { code: string; message: string },
): string => {
  const connu = (CODES_CONNUS as readonly string[]).includes(e.code);
  if (!connu) return e.message;
  const phrase = t(`erreurs.${e.code}`);
  return e.message && e.message !== e.code
    ? `${phrase} (${e.message})`
    : phrase;
};
