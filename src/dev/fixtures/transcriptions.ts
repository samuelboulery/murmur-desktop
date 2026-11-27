import { emit } from "@tauri-apps/api/event";
import type {
  ApiError,
  EditOp,
  ExportFormat,
  FileJob,
  LibraryItem,
  LibraryQuery,
  ProjectDetail,
  SegmentView,
} from "@/bindings";

// Simulated library, editor and file queue. `?transcriptions=` picks a
// scenario for the captures: `vide` (empty library), `erreur` (every read
// fails), `file` (a busy queue). Projects `occupe` (edits refused: busy) and
// `longue` (4000 segments) are always there. Everything is invented.

const scenario = new URLSearchParams(location.search).get("transcriptions");
const maintenant = Date.now();
const JOUR = 86_400_000;
const iso = (ilYa: number) => new Date(maintenant - ilYa).toISOString();

const erreur = (code: ApiError["code"], message: string): ApiError => ({
  code,
  message,
});

const segment = (
  speaker: string | null,
  text: string,
  start_ms: number,
  fin = start_ms + 4000,
  favorite = false,
): SegmentView => ({ speaker, text, start_ms, end_ms: fin, favorite });

const ENTRETIEN: SegmentView[] = [
  segment(
    "Claire",
    "Bonjour à toutes et à tous, merci d'être là pour cet entretien.",
    0,
    4200,
  ),
  segment(
    "Claire",
    "Nous allons parler du lancement de la nouvelle saison.",
    4200,
    8000,
    true,
  ),
  segment(
    "Malik",
    "Avec plaisir. Le calendrier est tenu, les équipes sont prêtes.",
    8000,
    12500,
  ),
  segment(
    "Malik",
    "Il reste à finaliser la liste des invités et la salle.",
    12500,
    17000,
  ),
  segment(
    "Claire",
    "Très bien. Et côté budget, où en sommes-nous ?",
    17000,
    20500,
  ),
  segment(
    "Malik",
    "Le budget est validé, avec une marge de dix pour cent.",
    20500,
    25000,
  ),
  segment(null, "Très bien. Très bien.", 25000, 26500),
  segment(
    "Claire",
    "Alors nous nous retrouvons jeudi pour le point final.",
    26500,
    31000,
  ),
];

const longue = (): SegmentView[] =>
  Array.from({ length: 4000 }, (_, i) =>
    segment(
      i % 3 === 0 ? "Camille" : i % 3 === 1 ? "Noé" : "Inès",
      `Segment numéro ${i + 1} de la longue transcription, pour le rendu par fenêtre.`,
      i * 3000,
      i * 3000 + 2800,
      i % 97 === 0,
    ),
  );

interface Projet {
  item: LibraryItem;
  detail: ProjectDetail;
  pile: SegmentView[][];
}

const mots = (s: SegmentView[]) =>
  s.reduce((n, x) => n + x.text.split(/\s+/).filter(Boolean).length, 0);

const projet = (
  id: string,
  title: string,
  kind: "transcription" | "meeting",
  ilYa: number,
  segments: SegmentView[],
  extra: Partial<LibraryItem> = {},
  source: string | null = `/media/${id}.wav`,
): Projet => {
  const duree = Math.round(segments[segments.length - 1].end_ms / 1000);
  const item: LibraryItem = {
    id,
    title,
    kind,
    created_at: iso(ilYa),
    modified_at: iso(ilYa),
    started_at: kind === "meeting" ? iso(ilYa) : null,
    duration_secs: duree,
    language: "fr",
    tags: [],
    favorites: segments.filter((s) => s.favorite).length,
    word_count: mots(segments),
    has_summary: false,
    actions_left: 0,
    source_name: kind === "meeting" ? null : `${id}.wav`,
    ...extra,
  };
  const detail: ProjectDetail = {
    id,
    title,
    kind,
    language: "fr",
    created_at: item.created_at,
    modified_at: item.modified_at,
    duration_secs: duree,
    processing_secs: 41,
    source,
    tracks: source ? [{ label: "", path: source }] : [],
    summary: null,
    notes: null,
    tags: item.tags,
    segments,
    speakers: [],
    meeting: null,
    words_exportable: true,
    can_undo: false,
  };
  const p = { item, detail, pile: [] };
  recalculer(p);
  return p;
};

const recalculer = (p: Projet) => {
  const d = p.detail;
  d.speakers = [
    ...new Set(
      d.segments.map((s) => s.speaker).filter((x): x is string => !!x),
    ),
  ];
  d.can_undo = p.pile.length > 0;
  p.item.favorites = d.segments.filter((s) => s.favorite).length;
  p.item.word_count = mots(d.segments);
  p.item.tags = d.tags;
  p.item.title = d.title;
};

const base = (): Projet[] =>
  scenario === "vide"
    ? []
    : [
        projet(
          "entretien",
          "Entretien de saison",
          "transcription",
          2 * 3600_000,
          ENTRETIEN,
          {
            tags: ["saison", "interview"],
          },
        ),
        projet(
          "conference",
          "Conférence d'ouverture",
          "transcription",
          3 * JOUR,
          ENTRETIEN.slice(0, 5),
          {
            tags: ["événement"],
          },
        ),
        projet(
          "memo",
          "Mémo vocal du lundi",
          "transcription",
          9 * JOUR,
          ENTRETIEN.slice(5),
          {},
        ),
        projet(
          "longue",
          "Table ronde (longue)",
          "transcription",
          20 * JOUR,
          longue(),
        ),
        projet(
          "occupe",
          "Fichier en cours de traitement",
          "transcription",
          3600_000,
          ENTRETIEN.slice(0, 3),
        ),
        projet(
          "2026-11-24-atelier",
          "Atelier de cadrage",
          "meeting",
          3 * JOUR,
          ENTRETIEN.slice(2, 5),
        ),
        projet(
          "2026-11-26-point-hebdo",
          "Point hebdomadaire",
          "meeting",
          JOUR,
          ENTRETIEN.slice(0, 4),
          {
            has_summary: true,
            tags: ["équipe"],
          },
          "/media/point-hebdo/moi/x.wav",
        ),
      ];

let projets = base();
const ouverts = new Set<string>();
const trouve = (id: string) => {
  const p = projets.find((x) => x.item.id === id);
  if (!p) throw erreur("not_found", `Projet introuvable : ${id}`);
  return p;
};
const copie = (d: ProjectDetail): ProjectDetail => structuredClone(d);

const plier = (s: string) =>
  s
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase();

export const listLibrary = (q: LibraryQuery): LibraryItem[] => {
  if (scenario === "erreur")
    throw erreur(
      "internal",
      "La bibliothèque n'a pas pu être lue : dossier verrouillé.",
    );
  const mot = plier(q.search ?? "").trim();
  const trouves = projets
    .map((p) => p.item)
    .filter(
      (i) =>
        (q.kind === null || i.kind === q.kind) &&
        (!q.tag || i.tags.includes(q.tag)) &&
        (!q.favorites_only || i.favorites > 0) &&
        (mot === "" ||
          plier(
            [
              i.title,
              ...i.tags,
              ...trouve(i.id).detail.segments.map((s) => s.text),
            ].join("\n"),
          ).includes(mot)),
    );
  const clef = {
    modified: "modified_at",
    created: "created_at",
    title: "title",
  }[q.sort] as "modified_at" | "created_at" | "title";
  trouves.sort((a, b) =>
    clef === "title"
      ? a.title.localeCompare(b.title)
      : b[clef].localeCompare(a[clef]),
  );
  return structuredClone(trouves);
};

export const listLibraryTags = () =>
  [...new Set(projets.flatMap((p) => p.item.tags))].sort((a, b) =>
    a.localeCompare(b),
  );

export const openProject = (id: string) => {
  if (id === "2026-11-24-atelier")
    throw erreur("busy", "Cette réunion est encore en cours de traitement.");
  const p = trouve(id);
  ouverts.add(id);
  return copie(p.detail);
};
export const closeProject = (id: string) => {
  ouverts.delete(id);
  return null;
};

const appliquer = (segs: SegmentView[], op: EditOp): SegmentView[] => {
  const s = structuredClone(segs);
  const hors = (i: number) => {
    if (i < 0 || i >= s.length)
      throw erreur("invalid_input", `Segment ${i} hors de la liste.`);
  };
  switch (op.op) {
    case "set_text":
      hors(op.index);
      if (op.text.trim() === "")
        throw erreur("invalid_input", "Texte vide : supprimez le segment.");
      s[op.index].text = op.text;
      return s;
    case "merge_with_next": {
      hors(op.index + 1);
      const [a, b] = [s[op.index], s[op.index + 1]];
      s.splice(op.index, 2, {
        ...a,
        text: `${a.text} ${b.text}`,
        end_ms: b.end_ms,
        favorite: a.favorite || b.favorite,
      });
      return s;
    }
    case "split": {
      hors(op.index);
      const a = s[op.index];
      const car = [...a.text];
      const gauche = car.slice(0, op.at_char).join("").trim();
      const droite = car.slice(op.at_char).join("").trim();
      if (!gauche || !droite)
        throw erreur(
          "invalid_input",
          "Coupe hors du texte : deux parties non vides requises.",
        );
      const milieu = Math.round(
        a.start_ms + ((a.end_ms - a.start_ms) * op.at_char) / car.length,
      );
      s.splice(
        op.index,
        1,
        { ...a, text: gauche, end_ms: milieu },
        { ...a, text: droite, start_ms: milieu },
      );
      return s;
    }
    case "set_speaker":
      hors(op.index);
      s[op.index].speaker = op.speaker;
      return s;
    case "rename_speaker":
      return s.map((x) =>
        x.speaker === op.from ? { ...x, speaker: op.to } : x,
      );
    case "delete_segment":
      hors(op.index);
      s.splice(op.index, 1);
      return s;
    case "delete_matching": {
      hors(op.index);
      const cle = plier(s[op.index].text.trim());
      return s.filter((x) => plier(x.text.trim()) !== cle);
    }
    case "set_favorite":
      hors(op.index);
      s[op.index].favorite = op.favorite;
      return s;
    case "insert_after":
      hors(op.index);
      s.splice(
        op.index + 1,
        0,
        segment(null, "", s[op.index].end_ms, s[op.index].end_ms),
      );
      return s;
    case "set_bounds":
      hors(op.index);
      s[op.index].end_ms = Math.max(op.end_ms, 0);
      s[op.index].start_ms = Math.min(
        Math.max(op.start_ms, 0),
        s[op.index].end_ms,
      );
      return s;
    case "shift_all":
      return s.map((x) => ({
        ...x,
        start_ms: Math.max(0, x.start_ms + op.delta_ms),
        end_ms: Math.max(0, x.end_ms + op.delta_ms),
      }));
    case "replace_all": {
      const cherche = plier(op.find);
      if (!cherche || !s.some((x) => plier(x.text).includes(cherche)))
        throw erreur(
          "invalid_input",
          "Rien à remplacer : le texte cherché est introuvable.",
        );
      return s.map((x) => ({
        ...x,
        text: x.text.replace(
          new RegExp(op.find.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "gi"),
          op.replace,
        ),
      }));
    }
    case "merge_into_sentences": {
      const sortie: SegmentView[] = [];
      for (const x of s) {
        const dernier = sortie[sortie.length - 1];
        if (dernier && !/[.!?…]$/.test(dernier.text))
          Object.assign(dernier, {
            text: `${dernier.text} ${x.text}`,
            end_ms: x.end_ms,
          });
        else sortie.push({ ...x });
      }
      return sortie;
    }
    case "clean": {
      const sortie: SegmentView[] = [];
      for (const x of s) {
        const dernier = sortie[sortie.length - 1];
        if (dernier && dernier.text === x.text) dernier.end_ms = x.end_ms;
        else sortie.push({ ...x });
      }
      return sortie;
    }
  }
};

export const editProject = (id: string, op: EditOp) => {
  const p = trouve(id);
  if (id === "occupe")
    throw erreur("busy", "Le projet est en cours de transcription.");
  if (!ouverts.has(id)) throw erreur("not_found", "Projet non ouvert.");
  const apres = appliquer(p.detail.segments, op);
  p.pile.push(p.detail.segments);
  p.detail.segments = apres;
  recalculer(p);
  return copie(p.detail);
};

export const undoProject = (id: string) => {
  const p = trouve(id);
  const avant = p.pile.pop();
  if (!avant) throw erreur("invalid_input", "Rien à annuler.");
  p.detail.segments = avant;
  recalculer(p);
  return copie(p.detail);
};

export const setProjectTags = (id: string, tags: string[]) => {
  const p = trouve(id);
  const propres = [...new Set(tags.map((t) => t.trim()).filter(Boolean))];
  p.detail.tags = propres;
  recalculer(p);
  return propres;
};

export const renameMeeting = (id: string, title: string) => {
  const p = trouve(id);
  p.detail.title = title;
  recalculer(p);
  return null;
};

export const deleteMeeting = (id: string) => {
  trouve(id);
  projets = projets.filter((p) => p.item.id !== id);
  return null;
};

export const revealProjectSource = (id: string) => {
  if (!trouve(id).detail.source) throw erreur("io", "Le média n'est plus là.");
  return null;
};

// Exports: a short text per format, enough to see the options reach Rust.
const horodate = (ms: number) => {
  const s = Math.floor(ms / 1000);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
};
export const exportProjectText = (
  id: string,
  format: ExportFormat,
  options: { favorites_only: boolean; template: string; timestamps: boolean },
) => {
  if (format === "docx")
    throw erreur(
      "invalid_input",
      "Le format docx ne s'écrit que dans un fichier.",
    );
  const d = trouve(id).detail;
  return d.segments
    .filter((s) => !options.favorites_only || s.favorite)
    .map((s) => {
      const t =
        options.timestamps || format === "perso"
          ? `[${horodate(s.start_ms)}] `
          : "";
      return `${t}${s.speaker ? `${s.speaker} : ` : ""}${s.text}`;
    })
    .join("\n");
};
export const exportFileName = (
  id: string,
  format: ExportFormat,
  withWords: boolean,
) =>
  `${trouve(id).detail.title}${withWords ? "-mots" : ""}.${format === "perso" ? "txt" : format}`;
export const exportProject = (_id: string, _f: ExportFormat, path: string) =>
  path;

// File queue.
let jobs: FileJob[] =
  scenario === "file"
    ? [
        {
          id: "j1",
          names: ["reunion-client.m4a"],
          state: { state: "transcribing", percent: 42 },
        },
        {
          id: "j2",
          names: ["appel-fournisseur.mp3"],
          state: { state: "waiting" },
        },
        {
          id: "j3",
          names: ["entretien.wav"],
          state: { state: "done", project_id: "entretien" },
        },
        {
          id: "j4",
          names: ["bruit.ogg"],
          state: {
            state: "failed",
            message: "Le fichier est vide ou illisible.",
          },
        },
        {
          id: "j5",
          names: ["moi.wav", "autres.wav"],
          state: { state: "waiting" },
        },
      ]
    : [];
const diffuser = () => void emit("file-jobs-changed", { jobs });
export const listFileJobs = () => jobs;
export const queueFiles = (paths: string[], asTracks: boolean): FileJob[] => {
  if (location.search.includes("modele=absent"))
    throw erreur(
      "no_transcription_model",
      "Aucun modèle de transcription n'est choisi.",
    );
  const noms = paths.map((p) => p.split(/[\\/]/).pop() ?? p);
  const nouveaux: FileJob[] = asTracks
    ? [{ id: `j${Date.now()}`, names: noms, state: { state: "waiting" } }]
    : noms.map((n, i) => ({
        id: `j${Date.now()}${i}`,
        names: [n],
        state: { state: "waiting" },
      }));
  jobs = [...jobs, ...nouveaux];
  diffuser();
  return nouveaux;
};
export const cancelFileJob = (id: string) => {
  jobs = jobs.map((j) =>
    j.id === id ? { ...j, state: { state: "cancelled" } } : j,
  );
  diffuser();
  return null;
};
export const dismissFileJob = (id: string) => {
  jobs = jobs.filter((j) => j.id !== id);
  diffuser();
  return null;
};
