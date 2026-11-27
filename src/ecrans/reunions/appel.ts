import { convertFileSrc } from "@tauri-apps/api/core";
import type { ApiError } from "@/bindings";

type Resultat<T> =
  { status: "ok"; data: T } | { status: "error"; error: ApiError | string };

export type Reponse<T> =
  { ok: true; data: T } | { ok: false; code: string; message: string };

/**
 * Settles a command. Failure keeps its `code` (an `ApiError`'s, or the bare
 * string of a legacy command, which is how `summarize_meeting` says
 * `no_text_model`) so a screen can branch on it, and its message, which is
 * shown. A rejection of the IPC itself reads the same way.
 */
export const appeler = async <T>(
  commande: Promise<Resultat<T>> | Promise<T>,
  direct = false,
): Promise<Reponse<T>> => {
  try {
    const r = await commande;
    if (direct) return { ok: true, data: r as T };
    const resultat = r as Resultat<T>;
    if (resultat.status === "ok") return { ok: true, data: resultat.data };
    console.error("command failed:", resultat.error);
    return typeof resultat.error === "string"
      ? { ok: false, code: resultat.error, message: resultat.error }
      : { ok: false, ...resultat.error };
  } catch (e) {
    console.error("command rejected:", e);
    const message =
      typeof (e as { message?: unknown })?.message === "string"
        ? (e as { message: string }).message
        : String(e);
    return { ok: false, code: "internal", message };
  }
};

/** A command that returns its value without a `Result` (`list_meetings`). */
export const lire = <T>(commande: Promise<T>) => appeler(commande, true);

export const CODES_CONNUS = [
  "no_text_model",
  "missing_model",
  "missing_tool",
  "busy",
  "not_found",
  "permission_denied",
  "unsupported",
  "io",
  "invalid_input",
] as const;

/**
 * URL the webview can play for a file on disk. Outside Tauri (the browser
 * mock) there is no asset protocol: nothing to play, said in the console.
 */
export const urlFichier = (chemin: string): string => {
  try {
    return convertFileSrc(chemin);
  } catch (e) {
    console.warn("no asset protocol, audio disabled:", e);
    return "";
  }
};
