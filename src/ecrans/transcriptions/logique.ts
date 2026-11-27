// Pure logic of the Transcriptions screen: search, timestamps, labels. No
// React and no Tauri, so `node logique.test.ts` runs it.
import type { LibraryItem, SegmentView } from "@/bindings";

/** Case, accents and width ignored, as Rust and the Mac (`Bibliotheque.plier`) do. */
const plier = (c: string) =>
  c
    .normalize("NFKD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase();

/** Where `requete` occurs in `texte`: UTF-16 ranges of the original text. */
export const trouver = (
  texte: string,
  requete: string,
): { debut: number; fin: number }[] => {
  const cherche = plier(requete.trim());
  if (cherche === "") return [];
  // The folded text, and for each of its code units the original offset.
  let plie = "";
  const origine: number[] = [];
  let curseur = 0;
  for (const c of texte) {
    const f = plier(c);
    for (let i = 0; i < f.length; i++) origine.push(curseur);
    plie += f;
    curseur += c.length;
  }
  origine.push(curseur);
  const trouves: { debut: number; fin: number }[] = [];
  for (
    let i = plie.indexOf(cherche);
    i >= 0;
    i = plie.indexOf(cherche, i + 1)
  ) {
    // Never start inside a character whose fold is longer than one unit.
    if (i > 0 && origine[i] === origine[i - 1]) continue;
    trouves.push({ debut: origine[i], fin: origine[i + cherche.length] });
    i += cherche.length - 1;
  }
  return trouves;
};

export interface Occurrence {
  segment: number;
  debut: number;
  fin: number;
}

/** Every occurrence in the segments, in reading order. */
export const occurrences = (
  segments: SegmentView[],
  requete: string,
): Occurrence[] =>
  segments.flatMap((s, segment) =>
    trouver(s.text, requete).map((o) => ({ segment, ...o })),
  );

/** `texte` with the range replaced. */
export const remplacerPlage = (
  texte: string,
  o: { debut: number; fin: number },
  par: string,
) => texte.slice(0, o.debut) + par + texte.slice(o.fin);

/** Number of Unicode scalar values before the UTF-16 offset (`split.at_char`). */
export const caracteresAvant = (texte: string, decalage: number) =>
  [...texte.slice(0, decalage)].length;

/**
 * The segment heard at `ms`: the last one that started, as long as the next
 * does not hold the instant. Null before the first or without segments.
 */
export const courant = (segments: SegmentView[], ms: number): number | null => {
  let trouve: number | null = null;
  for (let i = 0; i < segments.length; i++) {
    if (segments[i].start_ms <= ms) trouve = i;
    else if (trouve !== null) break;
  }
  return trouve;
};

/** "1:05", or "1:02:05" past an hour (Mac: `minutes`). */
export const minutes = (ms: number) => {
  const s = Math.max(0, Math.floor(ms / 1000));
  const deux = (n: number) => String(n).padStart(2, "0");
  return s >= 3600
    ? `${Math.floor(s / 3600)}:${deux(Math.floor(s / 60) % 60)}:${deux(s % 60)}`
    : `${Math.floor(s / 60)}:${deux(s % 60)}`;
};

/** "1:05.250" with milliseconds, else "1:05" (Mac: `horodatage`). */
export const horodatage = (ms: number, millisecondes: boolean) =>
  millisecondes
    ? `${minutes(ms)}.${String(Math.floor(ms) % 1000).padStart(3, "0")}`
    : minutes(ms);

/** Playback speeds of the Mac's `Edition.vitesses`. */
export const VITESSES = [0.5, 0.75, 1, 1.25, 1.5, 2];

export const vitesseSuivante = (v: number, plus: boolean) => {
  const i = VITESSES.indexOf(v);
  const depart = i >= 0 ? i : VITESSES.indexOf(1);
  return VITESSES[
    Math.min(Math.max(depart + (plus ? 1 : -1), 0), VITESSES.length - 1)
  ];
};

/** "1×", "0,75×" (Mac: `nomVitesse`). */
export const nomVitesse = (v: number, langue: string) =>
  `${new Intl.NumberFormat(langue, { maximumFractionDigits: 2 }).format(v)}×`;

/** "−0,1 s", "+1 s" (Mac: `nomDecalage`). */
export const nomDecalage = (ms: number, langue: string) =>
  `${ms < 0 ? "−" : "+"}${new Intl.NumberFormat(langue, { maximumFractionDigits: 1 }).format(Math.abs(ms) / 1000)} s`;

/** "1 h 2 min 5 s" (Mac: `Duration.UnitsFormatStyle` abbreviated). */
export const duree = (secondes: number) => {
  const s = Math.max(1, Math.round(secondes));
  const h = Math.floor(s / 3600);
  const m = Math.floor(s / 60) % 60;
  const r = s % 60;
  return [h > 0 && `${h} h`, m > 0 && `${m} min`, r > 0 && `${r} s`]
    .filter(Boolean)
    .join(" ");
};

/** Hours and minutes only, for the count of a library: "11 h 42". */
export const dureeTotale = (secondes: number) => {
  const m = Math.round(secondes / 60);
  return m >= 60
    ? `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, "0")}`
    : `${m} min`;
};

/** Words of the transcript, as the Mac counts them. */
export const motsDe = (texte: string) =>
  texte.split(/\s+/).filter(Boolean).length;

/** First tags then "+2": three at most (Mac: `PastillesEtiquettes.court`). */
export const pastilles = (tags: string[], visibles = 3) => {
  const reste = tags.length - visibles;
  return [...tags.slice(0, visibles), ...(reste > 0 ? [`+${reste}`] : [])];
};

/** Sum of the durations of a list, for its count line. */
export const totalSecondes = (liste: LibraryItem[]) =>
  liste.reduce((somme, p) => somme + (p.duration_secs ?? 0), 0);

/** Speakers of the Mac's palette: the same name, the same dot, six tints. */
export const TEINTES_VOIX = [
  "bg-voix-1",
  "bg-voix-2",
  "bg-voix-3",
  "bg-voix-4",
  "bg-voix-5",
  "bg-voix-6",
];

/** Mac: `VueFichiers.couleur`. "Moi" stays neutral. */
export const teinteVoix = (nom: string) => {
  if (nom === "Moi") return "bg-encre-second";
  let h = 0;
  for (const c of nom) h = (Math.imul(h, 31) + c.codePointAt(0)!) & 0xffff;
  return TEINTES_VOIX[h % TEINTES_VOIX.length];
};

/** Folder of a path, either separator. */
export const dossierDe = (chemin: string) => {
  const i = Math.max(chemin.lastIndexOf("/"), chemin.lastIndexOf("\\"));
  return i < 0 ? "" : chemin.slice(0, i);
};

/** Joins a folder and a file name with the separator the folder uses. */
export const joindre = (dossier: string, nom: string) =>
  `${dossier}${dossier.includes("\\") ? "\\" : "/"}${nom}`;

export interface Fenetre {
  /** First and last (excluded) rows to render. */
  debut: number;
  fin: number;
  /** Heights of the spacers standing for the rows left out. */
  avant: number;
  apres: number;
  total: number;
}

/**
 * Window of a long list: rows of unknown height (`hauteurs` holds the
 * measured ones, `estimation` stands for the others) seen through a viewport
 * of `vue` px scrolled by `haut`, with `marge` px of rows kept on each side.
 */
export const fenetre = (
  hauteurs: ReadonlyMap<number, number>,
  n: number,
  estimation: number,
  haut: number,
  vue: number,
  marge: number,
): Fenetre => {
  let cumul = 0;
  let debut = n;
  let fin = n;
  let avant = 0;
  for (let i = 0; i < n; i++) {
    const h = hauteurs.get(i) ?? estimation;
    if (debut === n && cumul + h > haut - marge) {
      debut = i;
      avant = cumul;
    }
    if (debut !== n && fin === n && cumul >= haut + vue + marge) fin = i;
    cumul += h;
  }
  if (debut === n) debut = Math.max(0, n - 1);
  let apres = 0;
  for (let i = fin; i < n; i++) apres += hauteurs.get(i) ?? estimation;
  return { debut, fin, avant, apres, total: cumul };
};

/** Offset of row `i` from the top of the list. */
export const decalageDe = (
  hauteurs: ReadonlyMap<number, number>,
  i: number,
  estimation: number,
) => {
  let cumul = 0;
  for (let k = 0; k < i; k++) cumul += hauteurs.get(k) ?? estimation;
  return cumul;
};
