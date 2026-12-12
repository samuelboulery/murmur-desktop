import { z } from "zod";

/** Limits of the Mac (Remplacements.swift, Reglages.swift). */
export const MAX_REMPLACEMENTS = 200;
export const MAX_VOCABULAIRE = 200;

export interface Remplacement {
  from: string;
  to: string;
}

/**
 * Terms of the vocabulary: separated by line breaks, commas or semicolons,
 * straight quotes and spaces trimmed, empties and case-insensitive duplicates
 * dropped (Reglages.termesVocabulaire, SectionVocabulaire.termes).
 */
export const termesVocabulaire = (texte: string): string[] => {
  const vus = new Set<string>();
  const termes: string[] = [];
  for (const brut of texte.split(/[\r\n,;]+/)) {
    const terme = brut
      .trim()
      .replace(/^"+|"+$/g, "")
      .trim();
    const cle = terme.toLowerCase();
    if (!terme || vus.has(cle)) continue;
    vus.add(cle);
    termes.push(terme);
  }
  return termes;
};

const schemaJson = z.array(
  z.union([
    z.object({ from: z.string(), to: z.string() }),
    // The Mac's export.
    z
      .object({ de: z.string(), vers: z.string() })
      .transform((r) => ({ from: r.de, to: r.vers })),
  ]),
);

/** One CSV line into its columns: commas, semicolons or tabs, doubled quotes. */
const colonnes = (ligne: string): string[] => {
  const separateur = ligne.includes("\t") ? "\t" : /[,;]/;
  const champs: string[] = [];
  let courant = "";
  let entre = false;
  for (let i = 0; i < ligne.length; i++) {
    const c = ligne[i];
    if (c === '"') {
      if (entre && ligne[i + 1] === '"') {
        courant += '"';
        i++;
      } else entre = !entre;
    } else if (
      !entre &&
      (typeof separateur === "string" ? c === separateur : separateur.test(c))
    ) {
      champs.push(courant);
      courant = "";
    } else courant += c;
  }
  champs.push(courant);
  return champs.map((x) => x.trim());
};

/**
 * Rules from a JSON file (klythi's export or the Mac's) or a two-column CSV
 * (`from,to`, a header line is skipped). Throws an Error with a readable
 * message when the file holds nothing usable.
 */
export const lireRemplacements = (
  contenu: string,
  nom: string,
): Remplacement[] => {
  const texte = contenu.replace(/^﻿/, "").trim();
  let regles: Remplacement[];
  if (nom.toLowerCase().endsWith(".json") || texte.startsWith("[")) {
    let brut: unknown;
    try {
      brut = JSON.parse(texte);
    } catch {
      throw new Error("json");
    }
    const lu = schemaJson.safeParse(brut);
    if (!lu.success) throw new Error("json");
    regles = lu.data;
  } else {
    regles = texte
      .split(/\r?\n/)
      .filter((l) => l.trim())
      .map(colonnes)
      .filter((c) => c.length >= 2)
      .map((c) => ({ from: c[0], to: c[1] }));
    const [premiere] = regles;
    if (
      premiere &&
      /^(de|from)$/i.test(premiere.from) &&
      /^(vers|to)$/i.test(premiere.to)
    )
      regles.shift();
  }
  regles = regles.filter((r) => r.from.trim());
  if (!regles.length) throw new Error("vide");
  return regles;
};

const plier = (s: string) =>
  s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().trim();

/** Existing rules, then the new ones whose spoken word is not already there. */
export const fusionner = (
  existantes: Remplacement[],
  nouvelles: Remplacement[],
): { regles: Remplacement[]; ecartees: number } => {
  const vus = new Set(existantes.map((r) => plier(r.from)));
  const regles = [...existantes];
  let ecartees = 0;
  for (const r of nouvelles) {
    const cle = plier(r.from);
    if (vus.has(cle)) ecartees++;
    else {
      vus.add(cle);
      regles.push(r);
    }
  }
  return { regles, ecartees };
};

/** Dictated punctuation, in French (Remplacements.ponctuationFr). */
export const PONCTUATION_FR: Remplacement[] = [
  { from: "point à la ligne", to: ".\n" },
  { from: "nouveau paragraphe", to: "\n\n" },
  { from: "à la ligne", to: "\n" },
  { from: "point d'exclamation", to: "!" },
  { from: "point d'interrogation", to: "?" },
  { from: "point virgule", to: ";" },
  { from: "points de suspension", to: "…" },
  { from: "point final", to: "." },
  { from: "deux points", to: ":" },
  { from: "virgule", to: "," },
  { from: "ouvrez les guillemets", to: "«" },
  { from: "ouvre les guillemets", to: "«" },
  { from: "fermez les guillemets", to: "»" },
  { from: "ferme les guillemets", to: "»" },
  { from: "ouvrez la parenthèse", to: "(" },
  { from: "fermez la parenthèse", to: ")" },
];
