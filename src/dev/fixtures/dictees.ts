import type {
  ApiError,
  Dictation,
  DictationPage,
  DictationQuery,
} from "@/bindings";

// Simulated history. `?dictees=` picks a scenario for the captures:
// `vide` (nothing yet), `erreur` (every read fails), `beaucoup` (120 entries,
// to page through). Times are relative to now, so "Today" stays today.

const scenario = new URLSearchParams(location.search).get("dictees");

const maintenant = Math.floor(Date.now() / 1000);
const MINUTE = 60;
const HEURE = 3600;
const JOUR = 86_400;

const dictee = (
  id: number,
  ilYa: number,
  text: string,
  extra: Partial<Dictation> = {},
): Dictation => ({
  id,
  text,
  raw_text: null,
  timestamp: maintenant - ilYa,
  app_name: null,
  app_id: null,
  mode_name: null,
  language: "fr",
  audio_ms: null,
  audio_file: null,
  deleted_at: null,
  ...extra,
});

/** Invented, neutral sentences: never a real dictation. */
const base = (): Dictation[] => [
  dictee(
    8,
    4 * MINUTE,
    "Penser à arroser les plantes du bureau avant vendredi.",
    {
      app_name: "Notes",
      app_id: "notes.exe",
      mode_name: "Voix brute",
      audio_ms: 4200,
      audio_file: "dictee-8.wav",
    },
  ),
  dictee(
    7,
    52 * MINUTE,
    "La réunion de suivi est déplacée à quatorze heures, salle bleue.",
    {
      app_name: "Courriel",
      app_id: "mail.exe",
      mode_name: "Message",
      raw_text:
        "euh la réunion de suivi est déplacée à quatorze heures salle bleue",
      audio_ms: 6100,
    },
  ),
  dictee(
    6,
    3 * HEURE,
    "Bonjour, je confirme l'envoi du dossier demain matin. Bien cordialement.",
    {
      app_name: "Courriel",
      app_id: "mail.exe",
      mode_name: "Courriel",
    },
  ),
  dictee(5, 26 * HEURE, "Liste de courses : pain, tomates, café, papier.", {
    app_name: "Notes",
    app_id: "notes.exe",
  }),
  dictee(
    4,
    27 * HEURE,
    "Un texte un peu plus long pour voir la troncature d'une ligne de dictée dans la liste : il continue encore, et encore, jusqu'à dépasser largement la largeur disponible de la colonne de lecture.",
    {
      mode_name: "Note",
    },
  ),
  dictee(3, 6 * JOUR, "Réserver la salle pour le point du lundi."),
  dictee(2, 9 * JOUR, "Appeler le garage pour le contrôle technique.", {
    app_name: "Navigateur",
  }),
  dictee(
    1,
    400 * JOUR,
    "Une dictée de l'an dernier, pour le titre avec l'année.",
  ),
];

const corbeilleBase = (): Dictation[] => [
  dictee(12, 2 * JOUR, "Brouillon abandonné, à ne pas garder.", {
    deleted_at: maintenant - 3 * JOUR,
  }),
  dictee(11, 5 * JOUR, "Une idée de nom pour le projet, finalement écartée.", {
    deleted_at: maintenant - 12 * JOUR,
  }),
];

const beaucoup = (): Dictation[] =>
  Array.from({ length: 120 }, (_, i) =>
    dictee(
      1000 + i,
      (i + 1) * 20 * MINUTE,
      `Dictée de série numéro ${120 - i}, pour la pagination.`,
      {
        app_name: i % 3 === 0 ? "Notes" : null,
      },
    ),
  );

let vivantes =
  scenario === "vide" ? [] : scenario === "beaucoup" ? beaucoup() : base();
let corbeille = scenario === "vide" ? [] : corbeilleBase();

const erreurLecture: ApiError = {
  code: "internal",
  message: "L'historique n'a pas pu être lu : base de données verrouillée.",
};

/** Case and accents ignored, as Rust does. */
const nettoyer = (s: string) =>
  s
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase();

export const listDictations = (query: DictationQuery): DictationPage => {
  if (scenario === "erreur") throw erreurLecture;
  const source = query.trashed ? corbeille : vivantes;
  const mot = nettoyer(query.search ?? "").trim();
  const trouvees = mot
    ? source.filter((e) =>
        nettoyer(`${e.text} ${e.app_name ?? ""}`).includes(mot),
      )
    : source;
  const debut = query.cursor ?? 0;
  const limite = Math.min(query.limit ?? 50, 200);
  const fin = debut + limite;
  return {
    entries: trouvees.slice(debut, fin),
    next_cursor: fin < trouvees.length ? fin : null,
    total: trouvees.length,
  };
};

const trouver = (id: number): Dictation => {
  const e = [...vivantes, ...corbeille].find((d) => d.id === id);
  if (!e)
    throw {
      code: "not_found",
      message: `Dictée ${id} introuvable.`,
    } satisfies ApiError;
  return e;
};

export const getDictation = (id: number) => trouver(id);

export const trashDictations = (ids: number[]) => {
  const partent = vivantes.filter((e) => ids.includes(e.id));
  vivantes = vivantes.filter((e) => !ids.includes(e.id));
  corbeille = [
    ...partent.map((e) => ({ ...e, deleted_at: maintenant })),
    ...corbeille,
  ];
  return null;
};

export const trashAllDictations = () => {
  trashDictations(vivantes.map((e) => e.id));
  return null;
};

export const restoreDictation = (id: number) => {
  const e = { ...trouver(id), deleted_at: null };
  corbeille = corbeille.filter((d) => d.id !== id);
  vivantes = [...vivantes, e].sort((a, b) => b.timestamp - a.timestamp);
  return e;
};

export const purgeDictation = (id: number) => {
  corbeille = corbeille.filter((d) => d.id !== id);
  return null;
};

export const emptyDictationTrash = () => {
  corbeille = [];
  return null;
};

export const setDictationText = (id: number, text: string) => {
  const ancien = trouver(id);
  const e = { ...ancien, text, raw_text: ancien.raw_text ?? ancien.text };
  vivantes = vivantes.map((d) => (d.id === id ? e : d));
  return e;
};

export const reprocessDictation = (id: number, modeId: string) => {
  if (modeId === "00000003-0000-4000-8000-000000000000") {
    throw {
      code: "no_text_model",
      message: "Aucun modèle de texte n'est prêt.",
    } satisfies ApiError;
  }
  return `Version retraitée : ${trouver(id).text}`;
};
