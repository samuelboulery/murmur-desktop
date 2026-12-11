import type { ApiError } from "@/bindings";
import { phraseErreur } from "@/lib/erreurs";

export type Resultat<T> =
  { status: "ok"; data: T } | { status: "error"; error: ApiError | string };

export type Reponse<T> =
  | { ok: true; data: T }
  | { ok: false; code: ApiError["code"] | "ipc"; message: string };

/**
 * Settles a command: the data, or the sentence of the `ApiError`'s code
 * (`phraseErreur`). Rust's English message goes to the console only. The
 * code stays, for the screen to branch on (`busy`).
 */
export const appeler = async <T>(
  commande: Promise<Resultat<T>>,
): Promise<Reponse<T>> => {
  try {
    const r = await commande;
    if (r.status === "ok") return { ok: true, data: r.data };
    console.error("command failed:", r.error);
    if (typeof r.error === "string")
      return { ok: false, code: "internal", message: phraseErreur(r.error) };
    return {
      ok: false,
      code: r.error.code,
      message: phraseErreur(r.error, "transcriptions"),
    };
  } catch (e) {
    console.error("command rejected:", e);
    return {
      ok: false,
      code: "ipc",
      message: phraseErreur(e),
    };
  }
};
