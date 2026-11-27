export const SECTIONS = [
  "dictee",
  "raccourcis",
  "texte",
  "fichiers",
  "reunions",
  "historique",
  "avance",
  "apropos",
] as const;
export type SectionReglages = (typeof SECTIONS)[number];

/**
 * The settings of each section as they read on screen: what the contents
 * search finds. Translation keys of the `reglages` namespace.
 * ponytail: kept by hand next to the sections; a setting added without its
 * line here is reached by the contents, not by the search.
 */
export const LIBELLES: Record<SectionReglages, string[]> = {
  dictee: [
    "dictee.langue.langue",
    "dictee.pendant.hesitations",
    "dictee.pendant.sons",
    "dictee.pendant.couperSon",
    "dictee.micro.micro",
    "dictee.micro.sortie",
    "dictee.fenetre.fenetre",
    "dictee.fenetre.position",
    "dictee.audio.garder",
    "dictee.audio.efface",
    "dictee.session.ouvrir",
    "dictee.permissions.titre",
  ],
  raccourcis: [
    "raccourcis.dicter",
    "raccourcis.declenchement",
    "raccourcis.suivant",
    "raccourcis.repere",
    "raccourcis.carnet",
  ],
  texte: [
    "texte.collage.apres",
    "texte.vocabulaire.titre",
    "texte.vocabulaire.importer",
    "texte.remplacements.titre",
    "texte.remplacements.ponctuation",
  ],
  fichiers: [
    "fichiers.transcription.langue",
    "fichiers.export.horodatage",
    "fichiers.export.fin",
    "fichiers.export.millisecondes",
    "fichiers.export.caracteres",
    "fichiers.export.lignes",
    "fichiers.export.format",
    "fichiers.fin.nettoyer",
    "fichiers.fin.exporter",
    "fichiers.fin.dossier",
  ],
  reunions: [
    "reunions.detecter",
    "reunions.enchainer",
    "reunions.gabarit",
    "reunions.markdown",
    "reunions.position",
  ],
  historique: [
    "historique.garder",
    "historique.limite",
    "historique.duree",
    "historique.corbeille",
    "historique.vider",
  ],
  avance: ["avance.collage", "avance.acceleration.titre", "avance.icone"],
  apropos: ["apropos.version", "apropos.credit", "apropos.licences"],
};

/** Case, accents and spacing ignored (Bibliotheque.plier). */
export const plier = (s: string) =>
  s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().trim();
