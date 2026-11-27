import type { ApiError } from "@/bindings";

export type Resultat<T> =
  { status: "ok"; data: T } | { status: "error"; error: ApiError | string };

export type Reponse<T> = { ok: true; data: T } | { ok: false; message: string };

/**
 * Settles a command: the data, or the message of its `ApiError` (written in
 * Rust, shown as it is). A rejection of the IPC itself reads the same way.
 */
export const appeler = async <T>(
  commande: Promise<Resultat<T>>,
): Promise<Reponse<T>> => {
  try {
    const r = await commande;
    if (r.status === "ok") return { ok: true, data: r.data };
    console.error("command failed:", r.error);
    return {
      ok: false,
      message: typeof r.error === "string" ? r.error : r.error.message,
    };
  } catch (e) {
    console.error("command rejected:", e);
    return { ok: false, message: e instanceof Error ? e.message : String(e) };
  }
};
