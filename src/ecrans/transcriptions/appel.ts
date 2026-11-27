import type { ApiError } from "@/bindings";
import i18n from "@/i18n";

export type Resultat<T> =
  { status: "ok"; data: T } | { status: "error"; error: ApiError | string };

export type Reponse<T> =
  | { ok: true; data: T }
  | { ok: false; code: ApiError["code"] | "ipc"; message: string };

/** Codes whose translation says it all: Rust's English detail adds nothing. */
const SANS_DETAIL: readonly string[] = [
  "not_found",
  "busy",
  "no_transcription_model",
  "missing_model",
];

/** Codes the screen words itself; the others show Rust's message as it is. */
const CODES_TRADUITS = [
  "not_found",
  "busy",
  "no_transcription_model",
  "missing_model",
  "io",
  "unsupported",
  "permission_denied",
] as const;

/**
 * Settles a command: the data, or a readable message built from the
 * `ApiError`'s code (translated here) and its message (the detail Rust
 * gives). The code stays, for the screen to branch on (`busy`).
 */
export const appeler = async <T>(
  commande: Promise<Resultat<T>>,
): Promise<Reponse<T>> => {
  try {
    const r = await commande;
    if (r.status === "ok") return { ok: true, data: r.data };
    console.error("command failed:", r.error);
    if (typeof r.error === "string")
      return { ok: false, code: "internal", message: r.error };
    const connu = (CODES_TRADUITS as readonly string[]).includes(r.error.code);
    const base = connu ? i18n.t(`transcriptions:erreurs.${r.error.code}`) : "";
    return {
      ok: false,
      code: r.error.code,
      message: SANS_DETAIL.includes(r.error.code)
        ? base
        : [base, r.error.message].filter(Boolean).join(" "),
    };
  } catch (e) {
    console.error("command rejected:", e);
    return {
      ok: false,
      code: "ipc",
      message: e instanceof Error ? e.message : String(e),
    };
  }
};
