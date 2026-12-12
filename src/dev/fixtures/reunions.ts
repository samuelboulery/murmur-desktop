import type {
  MeetingDetail,
  MeetingJob,
  MeetingListItem,
  MeetingsAnswer,
  MeetingsState,
  ProjectDetail,
  UnnamedVoice,
} from "@/bindings";
import { sansAccent } from "@/ecrans/reunions/liste";

// Simulated meetings. `?reunions=` picks a scenario for the captures:
// `vide` (none), `erreur` (the list cannot be read), `enregistrement` (one is
// being recorded), `traitement` (jobs in every state), `sansmodele` (no text
// model: reports and questions fail). Dates are relative to now.

const scenario = new URLSearchParams(location.search).get("reunions");

const aujourdhui = (h: number, m: number, jours = 0) => {
  const d = new Date();
  d.setDate(d.getDate() - jours);
  d.setHours(h, m, 0, 0);
  return d.toISOString();
};

const COMPTE_RENDU = `En bref
La réunion a fixé le calendrier du trimestre et réparti les tâches.

Sujets abordés
- Calendrier du trimestre
- Répartition des tâches
- Budget des ateliers

Décisions
- Les ateliers commencent le mois prochain.

Actions
- Camille : envoyer le calendrier (vendredi)
- Rémi : réserver la salle

Prochaine réunion
- Jeudi, même heure.`;

const projets: ProjectDetail[] = [
  {
    id: "point-hebdo",
    title: "Point hebdomadaire",
    kind: "meeting",
    language: "fr",
    created_at: aujourdhui(0, 5),
    modified_at: aujourdhui(0, 40),
    duration_secs: 1860,
    processing_secs: 95,
    source: "C:\\Enregistrements\\point-hebdo\\autres.m4a",
    tracks: [
      { label: "Moi", path: "C:\\Enregistrements\\point-hebdo\\moi.m4a" },
      { label: "Autres", path: "C:\\Enregistrements\\point-hebdo\\autres.m4a" },
    ],
    summary: COMPTE_RENDU,
    notes: "0:47  Demander le budget\n12:20  Vérifier la date de l'atelier",
    tags: [],
    segments: [
      {
        speaker: "Moi",
        text: "Bonjour à tous, on commence par le calendrier.",
        start_ms: 2_000,
        end_ms: 6_000,
        favorite: false,
      },
      {
        speaker: "Camille",
        text: "Le calendrier est prêt, je l'envoie vendredi.",
        start_ms: 48_000,
        end_ms: 53_000,
        favorite: true,
      },
      {
        speaker: "Rémi",
        text: "Je m'occupe de réserver la salle pour les ateliers.",
        start_ms: 120_000,
        end_ms: 126_000,
        favorite: false,
      },
      {
        speaker: "Moi",
        text: "Parfait, on se retrouve jeudi à la même heure.",
        start_ms: 740_000,
        end_ms: 745_000,
        favorite: false,
      },
    ],
    speakers: ["Moi", "Camille", "Rémi"],
    meeting: {
      started_at: aujourdhui(0, 5),
      app: "Visio",
      template: "decisions",
      actions: [
        { text: "Camille : envoyer le calendrier (vendredi)", done: false },
        { text: "Rémi : réserver la salle", done: true },
      ],
    },
    words_exportable: true,
    can_undo: false,
  },
  {
    id: "atelier",
    title: "Atelier de cadrage",
    kind: "meeting",
    language: "fr",
    created_at: aujourdhui(14, 0, 1),
    modified_at: aujourdhui(15, 0, 1),
    duration_secs: 3420,
    processing_secs: 210,
    source: "C:\\Enregistrements\\atelier\\autres.m4a",
    tracks: [
      { label: "Autres", path: "C:\\Enregistrements\\atelier\\autres.m4a" },
    ],
    summary: null,
    notes: null,
    tags: [],
    segments: [
      {
        speaker: "Intervenant 1",
        text: "Pour cadrer, je propose de lister les besoins d'abord.",
        start_ms: 5_000,
        end_ms: 11_000,
        favorite: false,
      },
      {
        speaker: "Intervenant 2",
        text: "D'accord, et on fixe ensuite les priorités.",
        start_ms: 14_000,
        end_ms: 19_000,
        favorite: false,
      },
    ],
    speakers: ["Intervenant 1", "Intervenant 2"],
    meeting: {
      started_at: aujourdhui(14, 0, 1),
      app: null,
      template: "decisions",
      actions: [],
    },
    words_exportable: false,
    can_undo: false,
  },
  {
    id: "revue",
    title: "Revue de projet",
    kind: "meeting",
    language: "fr",
    created_at: aujourdhui(10, 0, 5),
    modified_at: aujourdhui(11, 0, 5),
    duration_secs: 45,
    processing_secs: 12,
    source: null,
    tracks: [],
    summary: "Résumé\n- Rien de notable.",
    notes: null,
    tags: [],
    segments: [],
    speakers: [],
    meeting: {
      started_at: aujourdhui(10, 0, 5),
      app: null,
      template: "general",
      actions: [],
    },
    words_exportable: false,
    can_undo: false,
  },
];

const retirees = new Set<string>();

const present = () => projets.filter((p) => !retirees.has(p.id));

const vide = scenario === "vide";

const item = (p: ProjectDetail): MeetingListItem => ({
  id: p.id,
  title: p.title,
  started_at: p.meeting?.started_at ?? p.created_at,
  duration_secs: p.duration_secs,
  has_summary: p.summary !== null,
  actions_left: p.meeting?.actions.filter((a) => !a.done).length ?? 0,
});

export const listMeetings = (query: string): MeetingListItem[] => {
  if (scenario === "erreur")
    throw { code: "io", message: "cannot read the library" };
  if (vide) return [];
  const q = sansAccent(query.trim());
  return present()
    .filter(
      (p) =>
        q === "" ||
        sansAccent(p.title).includes(q) ||
        p.segments.some((s) => sansAccent(s.text).includes(q)),
    )
    .map(item);
};

const jobs = (): MeetingJob[] =>
  scenario === "traitement"
    ? [
        {
          id: "j1",
          title: "Point produit",
          step: { state: "transcribing", track: "Autres", percent: 42 },
        },
        {
          id: "j2",
          title: "Entretien",
          step: { state: "summarizing", step: 2, total: 5 },
        },
        { id: "j3", title: "Appel client", step: { state: "pending" } },
        {
          id: "j4",
          title: "Débrief",
          step: { state: "failed", message: "The text model did not answer" },
        },
      ]
    : [];

export const meetingsState: MeetingsState = {
  recording:
    scenario === "enregistrement"
      ? {
          title: "Comité de pilotage",
          elapsed_secs: 754,
          tracks: [
            { label: "Moi", level: 0.35, heard: true, problem: null },
            { label: "Autres", level: 0.7, heard: true, problem: null },
          ],
          missing: [],
          paused: false,
        }
      : null,
  jobs: jobs(),
  revision: 1,
};

/** Whether this id is one of the Meetings screen's projects (index.ts routes on it). */
export const connait = (id: string) => projets.some((p) => p.id === id);

export const ouvrirProjet = (id: string): ProjectDetail => {
  const p = present().find((x) => x.id === id);
  if (!p) throw { code: "not_found", message: `no project ${id}` };
  return structuredClone(p);
};

const trouver = (id: string) => {
  const p = present().find((x) => x.id === id);
  if (!p) throw { code: "not_found", message: `no project ${id}` };
  return p;
};

export const renommer = (id: string, title: string) => {
  trouver(id).title = title;
  return null;
};

export const supprimer = (id: string) => {
  trouver(id);
  retirees.add(id);
  return null;
};

const detailDe = (p: ProjectDetail): MeetingDetail => ({
  id: p.id,
  title: p.title,
  started_at: p.meeting?.started_at ?? p.created_at,
  duration_secs: p.duration_secs,
  language: p.language,
  template: p.meeting?.template ?? "decisions",
  summary: p.summary,
  actions: p.meeting?.actions ?? [],
  segments: [],
  tracks: p.tracks,
});

export const cocher = (id: string, index: number, done: boolean) => {
  const p = trouver(id);
  const action = p.meeting?.actions[index];
  if (!action) throw { code: "invalid_input", message: "no such action" };
  action.done = done;
  return detailDe(p);
};

export const renommerVoix = (id: string, from: string, to: string) => {
  const p = trouver(id);
  for (const s of p.segments) if (s.speaker === from) s.speaker = to;
  p.speakers = [...new Set(p.speakers.map((n) => (n === from ? to : n)))];
  const restantes = inconnues.filter((v) => v.label !== from);
  inconnues.splice(0, inconnues.length, ...restantes);
  return detailDe(p);
};

export const resumer = (id: string) => {
  if (scenario === "sansmodele") throw "no_text_model";
  const p = trouver(id);
  p.summary = COMPTE_RENDU;
  return null;
};

export const titrer = (id: string) => {
  if (scenario === "sansmodele")
    throw { code: "no_text_model", message: "no text model is ready" };
  trouver(id).title = "Cadrage du trimestre";
  return "Cadrage du trimestre";
};

export const demander = (id: string, question: string) => {
  trouver(id);
  if (scenario === "sansmodele")
    throw { code: "no_text_model", message: "no text model is ready" };
  return `Camille enverra le calendrier vendredi. (Réponse simulée à : ${question})`;
};

export const demanderATous = (question: string): MeetingsAnswer => {
  if (scenario === "sansmodele")
    throw { code: "no_text_model", message: "no text model is ready" };
  return {
    answer: `Les ateliers commencent le mois prochain [1]. (Réponse simulée à : ${question})`,
    passages: [
      {
        number: 1,
        meeting_id: "point-hebdo",
        title: "Point hebdomadaire",
        started_at: aujourdhui(0, 5),
        position_ms: 200_000,
        text: "Les ateliers commencent le mois prochain.",
      },
      {
        number: 2,
        meeting_id: "point-hebdo",
        title: "Point hebdomadaire",
        started_at: aujourdhui(0, 5),
        position_ms: null,
        text: "Décisions : les ateliers commencent le mois prochain.",
      },
    ],
  };
};

const inconnues: UnnamedVoice[] = [
  {
    label: "Intervenant 1",
    speaking_ms: 612_000,
    sample_start_ms: 5_000,
    sample_end_ms: 11_000,
  },
  {
    label: "Intervenant 2",
    speaking_ms: 301_000,
    sample_start_ms: 14_000,
    sample_end_ms: 19_000,
  },
];

export const voixSansNom = (id: string): UnnamedVoice[] =>
  id === "atelier" ? inconnues.map((v) => ({ ...v })) : [];

export const nomDeFichier = (id: string, format: string) =>
  `${trouver(id).title}.${format === "perso" ? "txt" : format}`;

export const texteExporte = (id: string) =>
  trouver(id)
    .segments.map((s) => `${s.speaker ?? ""} : ${s.text}`)
    .join("\n");

/** `start_meeting`: the request is kept on `window` for a test to read. */
export const demarrer = (request: unknown) => {
  (window as unknown as { klythiDemarrage?: unknown }).klythiDemarrage =
    request;
  return null;
};
