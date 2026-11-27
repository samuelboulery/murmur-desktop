// Pure logic of the Dictations list: grouping, patching on events, measures.
// No React and no Tauri, so `node liste.test.ts` runs it.
import type { Dictation, DictationHistoryChanged } from "@/bindings";

export interface Liste {
  entries: Dictation[];
  /** Entries matching the query in all, loaded or not. */
  total: number;
  /** Cursor of the next page; null on the last one. */
  next: number | null;
}

export interface Vue {
  trashed: boolean;
  /** Trimmed search words sent to Rust. */
  search: string;
}

/** Sort key of a list: the latest first (the trash: latest deletion first). */
const rang = (e: Dictation, trashed: boolean) =>
  trashed ? (e.deleted_at ?? 0) : e.timestamp;

export const retirer = (liste: Liste, id: number): Liste =>
  liste.entries.some((e) => e.id === id)
    ? {
        ...liste,
        entries: liste.entries.filter((e) => e.id !== id),
        total: Math.max(0, liste.total - 1),
      }
    : liste;

/**
 * What a `DictationHistoryChanged` does to the list on screen. `refetch`:
 * the event cannot be applied by hand (a search is open, or many entries
 * moved), read the first page again. Applying the same event twice, or after
 * the command that caused it, changes nothing more.
 */
export const appliquer = (
  liste: Liste,
  evenement: DictationHistoryChanged,
  vue: Vue,
): { liste: Liste; refetch: boolean } => {
  switch (evenement.change) {
    case "reset":
      return { liste, refetch: true };
    case "purged":
      return { liste: retirer(liste, evenement.id), refetch: false };
    case "added":
    case "updated": {
      const { entry } = evenement;
      const ici = (entry.deleted_at !== null) === vue.trashed;
      if (!ici) return { liste: retirer(liste, entry.id), refetch: false };
      if (liste.entries.some((e) => e.id === entry.id)) {
        return {
          liste: {
            ...liste,
            entries: liste.entries.map((e) => (e.id === entry.id ? entry : e)),
          },
          refetch: false,
        };
      }
      // A new arrival under a search may or may not match it: Rust decides.
      if (vue.search !== "") return { liste, refetch: true };
      const entries = [...liste.entries, entry].sort(
        (a, b) => rang(b, vue.trashed) - rang(a, vue.trashed),
      );
      return {
        liste: { ...liste, entries, total: liste.total + 1 },
        refetch: false,
      };
    }
  }
};

/** Local calendar day of a Unix time, as a sortable key. */
const cleJour = (d: Date) =>
  `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;

export interface GroupeJour {
  cle: string;
  /** Midnight of the day, local time. */
  jour: Date;
  entries: Dictation[];
}

/** Entries grouped by local day, in the order received (latest first). */
export const parJour = (entries: Dictation[]): GroupeJour[] => {
  const groupes: GroupeJour[] = [];
  for (const entry of entries) {
    const date = new Date(entry.timestamp * 1000);
    const cle = cleJour(date);
    const dernier = groupes[groupes.length - 1];
    if (dernier?.cle === cle) dernier.entries.push(entry);
    else {
      groupes.push({
        cle,
        jour: new Date(date.getFullYear(), date.getMonth(), date.getDate()),
        entries: [entry],
      });
    }
  }
  return groupes;
};

/**
 * "Today", "Yesterday", else "Tuesday 4 November" (the year only when it
 * differs), first letter capitalised.
 */
export const titreJour = (
  jour: Date,
  maintenant: Date,
  langue: string,
  libelles: { aujourdhui: string; hier: string },
): string => {
  if (cleJour(jour) === cleJour(maintenant)) return libelles.aujourdhui;
  const veille = new Date(maintenant);
  veille.setDate(veille.getDate() - 1);
  if (cleJour(jour) === cleJour(veille)) return libelles.hier;
  const titre = new Intl.DateTimeFormat(langue, {
    weekday: "long",
    day: "numeric",
    month: "long",
    ...(jour.getFullYear() === maintenant.getFullYear()
      ? {}
      : { year: "numeric" }),
  }).format(jour);
  return titre.charAt(0).toUpperCase() + titre.slice(1);
};

// Intl.Segmenter is in every webview and in Node, but not in the project's TS lib.
interface Segmenteur {
  segment: (texte: string) => Iterable<{ isWordLike?: boolean }>;
}
const segments = (texte: string, granularite: "word" | "grapheme") =>
  Array.from(
    new (
      Intl as unknown as {
        Segmenter: new (l: undefined, o: { granularity: string }) => Segmenteur;
      }
    ).Segmenter(undefined, { granularity: granularite }).segment(texte),
  );

/** Words of a text, as the Mac counts them (`.byWords`). */
export const motsDe = (texte: string): number =>
  segments(texte, "word").filter((s) => s.isWordLike).length;

export interface Mesures {
  mots: number;
  caracteres: number;
  /** Seconds of sound, when known and at least one. */
  secondes: number | null;
  /** Words per minute, with the sound. */
  debit: number | null;
}

/** "12 words, 64 characters", plus the length and pace when the sound is known. */
export const mesures = (texte: string, audioMs: number | null): Mesures => {
  const mots = motsDe(texte);
  const duree = audioMs === null ? 0 : audioMs / 1000;
  return {
    mots,
    caracteres: segments(texte, "grapheme").length,
    secondes: duree >= 1 ? Math.round(duree) : null,
    debit: duree >= 1 ? Math.round((mots / duree) * 60) : null,
  };
};

/** Days before a trashed entry is erased for good (0: at the next pass). */
export const joursRestants = (
  supprimeeLe: number | null,
  joursCorbeille: number,
  maintenant: number,
): number => {
  if (supprimeeLe === null) return joursCorbeille;
  const ecoules = Math.floor((maintenant - supprimeeLe) / 86_400);
  return Math.max(0, joursCorbeille - ecoules);
};

/** "4 minutes ago": the unit that reads best for a gap in seconds. */
export const ilYa = (
  secondes: number,
): { valeur: number; unite: Intl.RelativeTimeFormatUnit } => {
  const s = Math.max(0, Math.round(secondes));
  if (s < 60) return { valeur: -s, unite: "second" };
  if (s < 3600) return { valeur: -Math.floor(s / 60), unite: "minute" };
  if (s < 86_400) return { valeur: -Math.floor(s / 3600), unite: "hour" };
  return { valeur: -Math.floor(s / 86_400), unite: "day" };
};
