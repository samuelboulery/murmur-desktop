import type {
  ApiError,
  AppRef,
  Mode,
  ModeDraft,
  ModesChanged,
} from "@/bindings";

// Simulated modes. `?modes=erreur` makes every read fail. Edits are kept in
// memory and checked the way Rust words its refusals, so the screen shows
// them as they will read.

const scenario = new URLSearchParams(location.search).get("modes");

const mode = (n: number, extra: Partial<Mode>): Mode => ({
  id: `0000000${n}-0000-4000-8000-000000000000`,
  name: "",
  icon: "mic",
  tint: "gray",
  processing: "raw",
  instructions: "",
  apps: [],
  context: false,
  shortcut: null,
  ...extra,
});

let modes: Mode[] = [
  mode(1, { name: "Voix brute" }),
  mode(2, {
    name: "Message",
    icon: "message",
    tint: "blue",
    processing: "message",
  }),
  mode(3, {
    name: "Courriel",
    icon: "mail",
    tint: "indigo",
    processing: "email",
    apps: ["outlook.exe"],
    context: true,
    shortcut: "ctrl+alt+m",
  }),
  mode(4, { name: "Note", icon: "note", tint: "orange", processing: "note" }),
  mode(5, {
    name: "Compte rendu",
    icon: "list",
    tint: "green",
    processing: "custom",
    instructions: "Mets le texte en puces courtes, à l'infinitif.",
  }),
];
let actif: string | null = null;

const refus = (message: string): never => {
  throw { code: "invalid_input", message } satisfies ApiError;
};

const verifier = (m: ModeDraft, id: string | null) => {
  if (m.name.trim() === "") refus("Le nom du mode est vide.");
  if (m.processing === "custom" && m.instructions.trim() === "")
    refus("Le traitement « Instructions à moi » demande des instructions.");
  if (m.instructions.length > 2000)
    refus(`Instructions de ${m.instructions.length} caractères, 2000 au plus.`);
  const pris = modes.find(
    (x) => x.id !== id && m.shortcut && x.shortcut === m.shortcut,
  );
  if (pris) refus(`Ce raccourci est déjà pris par le mode « ${pris.name} ».`);
};

const etat = (): ModesChanged => {
  if (scenario === "erreur")
    throw {
      code: "internal",
      message: "Les modes n'ont pas pu être lus : réglages illisibles.",
    } satisfies ApiError;
  return { modes, active_id: actif };
};

export const listModes = etat;

export const createMode = (draft: ModeDraft): Mode => {
  verifier(draft, null);
  if (modes.length >= 50) refus("50 modes au plus.");
  const cree: Mode = { ...draft, id: crypto.randomUUID() };
  modes = [...modes, cree];
  return cree;
};

export const updateMode = (m: Mode): Mode => {
  if (!modes.some((x) => x.id === m.id))
    throw {
      code: "not_found",
      message: "Mode introuvable.",
    } satisfies ApiError;
  verifier(
    {
      name: m.name,
      icon: m.icon ?? "mic",
      tint: m.tint ?? "blue",
      processing: m.processing ?? "raw",
      instructions: m.instructions ?? "",
      apps: m.apps ?? [],
      context: m.context ?? false,
      shortcut: m.shortcut ?? null,
    },
    m.id,
  );
  modes = modes.map((x) => (x.id === m.id ? m : x));
  return m;
};

export const deleteMode = (id: string) => {
  if (modes.length <= 1) refus("Le dernier mode ne peut pas être supprimé.");
  modes = modes.filter((m) => m.id !== id);
  if (actif === id) actif = null;
  return null;
};

export const reorderModes = (ids: string[]) => {
  modes = ids.map((id) => modes.find((m) => m.id === id) as Mode);
  return null;
};

export const setActiveMode = (id: string) => {
  actif = id;
  return null;
};

export const runningApps: AppRef[] = [
  { id: "outlook.exe", name: "Outlook" },
  { id: "notepad.exe", name: "Bloc-notes" },
  { id: "chrome.exe", name: "Navigateur" },
  { id: "code.exe", name: "Éditeur de code" },
];

export const listRunningApps = (): AppRef[] => {
  if (document.documentElement.dataset.mock === "macos")
    throw {
      code: "unsupported",
      message: "La liste des apps n'est pas encore disponible sur macOS.",
    } satisfies ApiError;
  return runningApps;
};
