import type { ApiError } from "@/bindings";
import { phraseErreur } from "@/lib/erreurs";

export type Resultat<T> =
  { status: "ok"; data: T } | { status: "error"; error: ApiError | string };

export type Reponse<T> = { ok: true; data: T } | { ok: false; message: string };

/**
 * Settles a command: the data, or the sentence of its `ApiError`'s code
 * (`phraseErreur`). Rust's English message goes to the console only.
 */
export const appeler = async <T>(
  commande: Promise<Resultat<T>>,
): Promise<Reponse<T>> => {
  try {
    const r = await commande;
    if (r.status === "ok") return { ok: true, data: r.data };
    console.error("command failed:", r.error);
    return { ok: false, message: phraseErreur(r.error, "dictees") };
  } catch (e) {
    console.error("command rejected:", e);
    return { ok: false, message: phraseErreur(e) };
  }
};
