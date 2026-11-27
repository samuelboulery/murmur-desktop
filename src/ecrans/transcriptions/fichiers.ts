import { open } from "@tauri-apps/plugin-dialog";
import { commands } from "@/bindings";
import { appeler } from "./appel";

/** What the picker offers: `FILE_EXTENSIONS` of files.rs. */
export const EXTENSIONS = [
  "wav",
  "mp3",
  "m4a",
  "aac",
  "flac",
  "ogg",
  "opus",
  "wma",
  "mp4",
  "m4v",
  "mov",
  "mkv",
  "webm",
  "avi",
  "wmv",
];

/** The system picker; null when cancelled, a message when it fails. */
export const choisir = async (
  multiple: boolean,
  nomFiltre: string,
): Promise<{ chemins: string[] } | { erreur: string }> => {
  try {
    const choix = await open({
      multiple,
      directory: false,
      filters: [{ name: nomFiltre, extensions: EXTENSIONS }],
    });
    if (!choix) return { chemins: [] };
    return { chemins: Array.isArray(choix) ? choix : [choix] };
  } catch (e) {
    console.error("open dialog failed:", e);
    return { erreur: e instanceof Error ? e.message : String(e) };
  }
};

/** Queues the files; the answer is the failure message, or null. */
export const mettreEnFile = async (paths: string[], asTracks: boolean) => {
  const r = await appeler(commands.queueFiles(paths, asTracks));
  return r.ok ? null : r.message;
};
