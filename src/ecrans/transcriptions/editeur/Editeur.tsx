import { platform } from "@tauri-apps/plugin-os";
import { Check, Pause, Play, Search, Undo2 } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import type { EditOp, ExportFormat } from "@/bindings";
import { useNavigation } from "@/app/navigation";
import {
  Bandeau,
  Bouton,
  ChampTexte,
  Dialogue,
  EtatVide,
  Icone,
  Menu,
  Page,
  Roue,
  type ElementMenu,
} from "@/ui";
import { basculerTag, etiqueter, renommer, reveler } from "../actionsProjet";
import type { Reponse } from "../appel";
import { DialogueEtiquette, DialogueRenommer } from "../DialoguesProjet";
import { useBibliothequeTags } from "./useTags";
import { LigneSegment, type ActionsSegment } from "./LigneSegment";
import {
  courant as segmentEntendu,
  duree,
  horodatage,
  motsDe,
  nomDecalage,
  nomVitesse,
  occurrences as trouverOccurrences,
  pastilles,
  remplacerPlage,
} from "../logique";
import { useExports } from "./useExports";
import { useFenetre } from "./useFenetre";
import { useLecteur } from "./useLecteur";
import { useProjet } from "./useProjet";

const FORMATS: ExportFormat[] = [
  "txt",
  "md",
  "srt",
  "vtt",
  "docx",
  "json",
  "csv",
  "html",
  "perso",
];

/**
 * Transcript editor (Mac: the editor of VueFichiers): segments with speaker
 * and time, text edited in place, player, search and replace, exports. The
 * project is Rust's (`open_project`, `edit_project`, `undo_project`).
 */
export const Editeur = ({ id }: { id: string }) => {
  const { t, i18n } = useTranslation("transcriptions");
  const { t: tc } = useTranslation("commun");
  const fermer = useNavigation((s) => s.fermer);
  const aller = useNavigation((s) => s.aller);
  const projet = useProjet(id);
  const { detail, brouillon, executer } = projet;
  const lecteur = useLecteur(detail?.tracks ?? []);
  const tags = useBibliothequeTags();

  const [millisecondes, setMillisecondes] = useState(false);
  const [suivre, setSuivre] = useState(true);
  const [favorisSeuls, setFavorisSeuls] = useState(false);
  const [personne, setPersonne] = useState<string | null>(null);
  const [rechercheOuverte, setRechercheOuverte] = useState(false);
  const [cherche, setCherche] = useState("");
  const [remplace, setRemplace] = useState("");
  const [occurrence, setOccurrence] = useState(0);
  const [bilan, setBilan] = useState<string | null>(null);
  const [focusRang, setFocusRang] = useState<number | null>(null);
  const [dialogue, setDialogue] = useState<
    | { type: "titre" }
    | { type: "etiquette" }
    | { type: "locuteurNouveau"; rang: number }
    | { type: "locuteurRenommer"; nom: string }
    | null
  >(null);

  const exports = useExports(detail, favorisSeuls, projet.setErreur);
  const lectureSeule = projet.occupe;
  const segments = useMemo(() => detail?.segments ?? [], [detail]);

  // Rows shown: the favorites view and the speaker filter, as the Mac's list.
  const visibles = useMemo(
    () =>
      segments.flatMap((s, i) =>
        (!favorisSeuls || s.favorite) &&
        (personne === null || s.speaker === personne)
          ? [i]
          : [],
      ),
    [segments, favorisSeuls, personne],
  );
  const { defilant, fenetre, surDefilement, montrer } = useFenetre(
    visibles.length,
  );

  const trouvees = useMemo(
    () => (rechercheOuverte ? trouverOccurrences(segments, cherche) : []),
    [rechercheOuverte, segments, cherche],
  );
  const visee = trouvees.length ? Math.min(occurrence, trouvees.length - 1) : 0;
  const segmentVise = trouvees.length ? trouvees[visee].segment : null;
  const segmentsTrouves = useMemo(
    () => new Set(trouvees.map((o) => o.segment)),
    [trouvees],
  );
  const entendu =
    lecteur.lecture || lecteur.tempsMs > 0
      ? segmentEntendu(segments, lecteur.tempsMs)
      : null;

  const rangVisible = (segment: number) => visibles.indexOf(segment);
  useEffect(() => {
    if (segmentVise === null) return;
    const r = rangVisible(segmentVise);
    if (r >= 0) montrer(r);
  }, [segmentVise, visee]);
  useEffect(() => {
    if (!suivre || !lecteur.lecture || entendu === null) return;
    const r = rangVisible(entendu);
    if (r >= 0) montrer(r);
  }, [entendu]);
  useEffect(() => {
    if (focusRang === null) return;
    const id = setTimeout(() => setFocusRang(null), 300);
    return () => clearTimeout(id);
  }, [focusRang]);
  useEffect(() => {
    setOccurrence(0);
    setBilan(null);
  }, [cherche]);

  if (!detail) {
    return (
      <Page
        titre={tc("rubriques.transcriptions.titre")}
        large
        fixe
        retour={{ libelle: t("retour.transcriptions"), action: fermer }}
      >
        {projet.erreurOuverture ? (
          <EtatVide
            titre={t("ouverture.echec")}
            texte={projet.erreurOuverture}
            icone={<Icone symbole="exclamationmark.triangle" cote={28} />}
            actions={
              <Bouton onClick={() => void projet.relire()}>
                {t("reessayer")}
              </Bouton>
            }
          />
        ) : (
          <div className="flex justify-center py-bloc">
            <Roue cote={18} libelle={t("chargement")} />
          </div>
        )}
      </Page>
    );
  }

  const reunion = detail.kind === "meeting";
  const gestionnaire = platform() === "macos" ? "Finder" : t("explorateur");
  const rangDe = (i: number) => segments[i];

  const choisirLocuteur = (rang: number, speaker: string | null) =>
    void executer({ op: "set_speaker", index: rang, speaker });
  const bord = (rang: number, b: "debut" | "fin", delta: number): EditOp => {
    const s = rangDe(rang);
    return {
      op: "set_bounds",
      index: rang,
      start_ms: b === "debut" ? Math.max(0, s.start_ms + delta) : s.start_ms,
      end_ms: b === "fin" ? Math.max(0, s.end_ms + delta) : s.end_ms,
    };
  };
  const actionsDe = (rang: number): ActionsSegment => ({
    taper: (texte) => projet.taper(rang, texte),
    valider: () => void projet.valider(),
    lireDepuis: () => lecteur.lireDepuis(rangDe(rang).start_ms),
    favori: () =>
      void executer({
        op: "set_favorite",
        index: rang,
        favorite: !rangDe(rang).favorite,
      }),
    scinder: (texte, auCar) => {
      projet.taper(rang, texte);
      void executer({ op: "split", index: rang, at_char: auCar }).then((ok) => {
        if (ok) setFocusRang(rang + 1);
      });
    },
    fusionner: () => void executer({ op: "merge_with_next", index: rang }),
    inserer: () =>
      void executer({ op: "insert_after", index: rang }).then((ok) => {
        if (ok) setFocusRang(rang + 1);
      }),
    supprimer: () => void executer({ op: "delete_segment", index: rang }),
    supprimerTout: () => void executer({ op: "delete_matching", index: rang }),
    locuteur: (nom) => choisirLocuteur(rang, nom),
    nouveauLocuteur: () => setDialogue({ type: "locuteurNouveau", rang }),
    bord: (b, delta) => void executer(bord(rang, b, delta)),
  });

  const suivant = () =>
    setOccurrence(trouvees.length ? (visee + 1) % trouvees.length : 0);
  const remplacerUne = async () => {
    const o = trouvees[visee];
    if (!o) return;
    const ok = await executer({
      op: "set_text",
      index: o.segment,
      text: remplacerPlage(segments[o.segment].text, o, remplace),
    });
    if (ok) setBilan(null);
  };
  const toutRemplacer = async () => {
    const n = trouvees.length;
    if (await executer({ op: "replace_all", find: cherche, replace: remplace }))
      setBilan(t("recherche.bilan", { count: n }));
  };

  const modifierProjet = async (suite: Promise<Reponse<unknown>>) => {
    const r = await suite;
    if (r.ok) await projet.relire();
    else projet.setErreur(r.message);
  };
  const nom = (ms: number) => nomDecalage(ms, i18n.language);

  const affichage: ElementMenu[] = [
    {
      libelle: t("affichage.millisecondes"),
      action: () => setMillisecondes((v) => !v),
      icone: <Coche vrai={millisecondes} />,
    },
    {
      libelle: t("affichage.suivre"),
      action: () => setSuivre((v) => !v),
      icone: <Coche vrai={suivre} />,
    },
    {
      libelle: t("affichage.favorisSeuls"),
      action: () => setFavorisSeuls((v) => !v),
      icone: <Coche vrai={favorisSeuls} />,
    },
    ...(detail.speakers.length > 0
      ? [
          {
            libelle: t("affichage.tout"),
            action: () => setPersonne(null),
            icone: <Coche vrai={personne === null} />,
          },
          ...detail.speakers.map((s) => ({
            libelle: t("affichage.personne", { nom: s }),
            action: () => setPersonne(s),
            icone: <Coche vrai={personne === s} />,
          })),
          ...detail.speakers.map((s) => ({
            libelle: t("affichage.renommer", { nom: s }),
            action: () => setDialogue({ type: "locuteurRenommer", nom: s }),
            desactive: lectureSeule,
          })),
        ]
      : []),
    {
      libelle: t("edition.phrases"),
      action: () => void executer({ op: "merge_into_sentences" }),
      desactive: lectureSeule,
    },
    {
      libelle: t("edition.nettoyer"),
      action: () => void executer({ op: "clean" }),
      desactive: lectureSeule,
    },
    ...[-100, 100].map((ms) => ({
      libelle: t("edition.decaler", { decalage: nom(ms) }),
      action: () => void executer({ op: "shift_all", delta_ms: ms }),
      desactive: lectureSeule,
    })),
  ];

  const menuExport: ElementMenu[] = [
    ...FORMATS.map((f) => ({
      libelle: t(`export.format.${f}`),
      action: () => void exports.exporter(f),
    })),
    { libelle: t("export.apercu"), action: () => void exports.apercuPerso() },
    {
      libelle: t("export.aCote"),
      action: () => void exports.ecrireACote(),
      desactive: !detail.source,
    },
    {
      libelle: t("export.mots"),
      action: () => void exports.exporter("json", true),
      desactive: !detail.words_exportable,
    },
  ];

  const etiquettesMenu: ElementMenu[] = [
    ...tags.tags.map((tag) => ({
      libelle: tag,
      action: () =>
        void modifierProjet(etiqueter(id, basculerTag(detail.tags, tag))).then(
          tags.recharger,
        ),
      icone: <Coche vrai={detail.tags.includes(tag)} />,
    })),
    {
      libelle: t("etiquettes.nouvelle"),
      action: () => setDialogue({ type: "etiquette" }),
    },
  ];

  const sousTitre = [
    detail.source?.split(/[\\/]/).pop(),
    detail.duration_secs != null ? duree(detail.duration_secs) : null,
    t("ligne.mots", {
      count: segments.reduce((n, s) => n + motsDe(s.text), 0),
    }),
    detail.processing_secs != null
      ? t("details.transcritEn", { duree: duree(detail.processing_secs) })
      : null,
  ]
    .filter(Boolean)
    .join(" · ");

  const message = projet.erreur;

  return (
    <div
      className="h-full"
      onKeyDown={(e) => {
        const mod = e.metaKey || e.ctrlKey;
        if (mod && !e.shiftKey && e.key.toLowerCase() === "z") {
          e.preventDefault();
          void projet.defaire();
        } else if (mod && e.shiftKey && e.key.toLowerCase() === "f") {
          e.preventDefault();
          setRechercheOuverte((v) => !v);
        } else if (mod && e.key.toLowerCase() === "f") {
          e.preventDefault();
          setRechercheOuverte(true);
        }
      }}
    >
      <Page
        large
        fixe
        titre={detail.title}
        sousTitre={sousTitre}
        retour={{
          libelle: reunion ? t("retour.reunions") : t("retour.transcriptions"),
          action: reunion ? () => aller("reunions") : fermer,
        }}
        actions={
          <Menu
            titre={t("export.titre")}
            elements={menuExport}
            alignement="droite"
          />
        }
      >
        {projet.occupe && (
          <Bandeau
            message={t("occupe")}
            actions={
              <Bouton onClick={() => void projet.relire()}>
                {t("reessayer")}
              </Bouton>
            }
          />
        )}
        {message && !projet.occupe && (
          <Bandeau
            message={message}
            actions={
              <Bouton onClick={() => projet.setErreur(null)}>
                {t("fermer")}
              </Bouton>
            }
          />
        )}
        {lecteur.erreur && (
          <Bandeau
            message={t("lecture.impossible", { chemin: lecteur.erreur })}
          />
        )}
        {exports.statut && (
          <p
            role="status"
            className="flex items-center gap-petit text-second text-encre-second"
          >
            <Check size={12} aria-hidden="true" />
            <span className="min-w-0 flex-1 truncate">{exports.statut}</span>
            <Bouton variante="fantome" onClick={() => exports.setStatut(null)}>
              {t("fermer")}
            </Bouton>
          </p>
        )}

        <div className="flex flex-wrap items-center gap-petit">
          <Bouton
            icone={
              lecteur.lecture ? (
                <Pause size={12} aria-hidden="true" />
              ) : (
                <Play size={12} aria-hidden="true" />
              )
            }
            disabled={!lecteur.possible}
            onClick={lecteur.basculer}
          >
            {lecteur.lecture ? t("lecture.pause") : t("lecture.lire")}
          </Bouton>
          <span
            aria-label={t("lecture.position")}
            className="min-w-[48px] text-second text-encre-second tabular-nums"
          >
            {horodatage(lecteur.tempsMs, millisecondes)}
          </span>
          <Bouton
            variante="icone"
            aria-label={t("lecture.plusLent")}
            title={t("lecture.plusLent")}
            disabled={!lecteur.possible}
            onClick={() => lecteur.changerVitesse(false)}
            icone={
              <Icone symbole="chevron.down" cote={12} className="rotate-90" />
            }
          />
          <span
            aria-label={t("lecture.vitesse", {
              v: nomVitesse(lecteur.vitesse, i18n.language),
            })}
            className="min-w-[40px] text-center text-second text-encre-second tabular-nums"
          >
            {nomVitesse(lecteur.vitesse, i18n.language)}
          </span>
          <Bouton
            variante="icone"
            aria-label={t("lecture.plusRapide")}
            title={t("lecture.plusRapide")}
            disabled={!lecteur.possible}
            onClick={() => lecteur.changerVitesse(true)}
            icone={<Icone symbole="chevron.right" cote={12} />}
          />
          <span className="flex-1" />
          <Menu
            titre={t("affichage.titre")}
            elements={affichage}
            alignement="droite"
          />
          <Bouton
            variante="icone"
            aria-label={t("edition.annuler")}
            title={t("edition.annulerAide")}
            disabled={!detail.can_undo || lectureSeule}
            onClick={() => void projet.defaire()}
            icone={<Undo2 size={14} aria-hidden="true" />}
          />
          <Bouton
            variante="icone"
            aria-label={t("recherche.ouvrir")}
            title={t("recherche.aide")}
            aria-pressed={rechercheOuverte}
            onClick={() => setRechercheOuverte((v) => !v)}
            icone={<Search size={14} aria-hidden="true" />}
          />
        </div>

        {rechercheOuverte && (
          <div className="flex flex-col gap-demi" role="search">
            <div className="flex flex-wrap items-center gap-petit">
              <ChampTexte
                autoFocus
                className="min-w-[160px] flex-1"
                placeholder={t("recherche.chercher")}
                aria-label={t("recherche.chercher")}
                value={cherche}
                onChange={(e) => setCherche(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") suivant();
                  if (e.key === "Escape") setRechercheOuverte(false);
                }}
              />
              <ChampTexte
                className="min-w-[160px] flex-1"
                placeholder={t("recherche.remplacerPar")}
                aria-label={t("recherche.remplacerPar")}
                value={remplace}
                disabled={lectureSeule}
                onChange={(e) => setRemplace(e.target.value)}
              />
              <span
                className="min-w-[72px] text-second text-encre-second tabular-nums"
                aria-live="polite"
              >
                {trouvees.length === 0
                  ? t("recherche.aucun")
                  : t("recherche.position", {
                      n: visee + 1,
                      total: trouvees.length,
                    })}
              </span>
            </div>
            <div className="flex flex-wrap items-center gap-petit">
              <Bouton disabled={trouvees.length === 0} onClick={suivant}>
                {t("recherche.suivant")}
              </Bouton>
              <Bouton
                disabled={trouvees.length === 0 || lectureSeule}
                onClick={() => void remplacerUne()}
              >
                {t("recherche.remplacer")}
              </Bouton>
              <Bouton
                disabled={cherche.trim() === "" || lectureSeule}
                onClick={() => void toutRemplacer()}
              >
                {t("recherche.toutRemplacer")}
              </Bouton>
              {bilan && (
                <span className="text-second text-encre-second">{bilan}</span>
              )}
            </div>
          </div>
        )}

        <div
          ref={defilant}
          onScroll={surDefilement}
          role="list"
          aria-label={t("segments.liste")}
          className="surface-taillee relative min-h-[200px] flex-1 select-text overflow-y-auto rounded-carte"
        >
          {visibles.length === 0 ? (
            <EtatVide
              titre={
                segments.length === 0
                  ? t("segments.aucun")
                  : t("segments.aucunVisible")
              }
              icone={<Icone symbole="doc.text" cote={28} />}
            />
          ) : (
            <div
              style={{
                paddingTop: fenetre.avant,
                paddingBottom: fenetre.apres,
              }}
            >
              {visibles.slice(fenetre.debut, fenetre.fin).map((rang) => {
                const s = segments[rang];
                return (
                  <div key={rang} role="listitem">
                    <LigneSegment
                      rang={rang}
                      segment={s}
                      texte={
                        brouillon?.index === rang ? brouillon.texte : s.text
                      }
                      speakers={detail.speakers}
                      millisecondes={millisecondes}
                      lectureSeule={lectureSeule}
                      focus={focusRang === rang}
                      dernier={rang === segments.length - 1}
                      ton={
                        rang === segmentVise
                          ? "vise"
                          : rang === entendu
                            ? "entendu"
                            : segmentsTrouves.has(rang)
                              ? "trouve"
                              : null
                      }
                      actions={actionsDe(rang)}
                    />
                  </div>
                );
              })}
            </div>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-petit">
          <Menu
            titre={
              detail.tags.length
                ? pastilles(detail.tags).join(", ")
                : t("etiquettes.titre")
            }
            elements={etiquettesMenu}
          />
          <Bouton
            disabled={lectureSeule}
            onClick={() => setDialogue({ type: "titre" })}
          >
            {t("menu.renommer")}
          </Bouton>
          <Bouton
            disabled={!detail.source}
            onClick={() =>
              void reveler(id).then((r) => !r.ok && projet.setErreur(r.message))
            }
          >
            {t("menu.reveler", { gestionnaire })}
          </Bouton>
          <span className="flex-1" />
          <Bouton
            icone={<Icone symbole="doc.text" cote={14} />}
            onClick={() => void exports.copier()}
          >
            {reunion ? t("export.copierReunion") : t("export.copier")}
          </Bouton>
        </div>
      </Page>

      <DialogueRenommer
        ouvert={dialogue?.type === "titre"}
        titre={detail.title}
        onFermer={() => setDialogue(null)}
        surRenommer={(titre) => {
          setDialogue(null);
          void modifierProjet(renommer(id, titre));
        }}
      />
      <DialogueRenommer
        ouvert={dialogue?.type === "locuteurNouveau"}
        titre=""
        libelle={t("segment.nouveauLocuteur")}
        action={t("segment.assigner")}
        onFermer={() => setDialogue(null)}
        surRenommer={(nomLocuteur) => {
          const d = dialogue;
          setDialogue(null);
          if (d?.type === "locuteurNouveau")
            choisirLocuteur(d.rang, nomLocuteur);
        }}
      />
      <DialogueRenommer
        ouvert={dialogue?.type === "locuteurRenommer"}
        titre={dialogue?.type === "locuteurRenommer" ? dialogue.nom : ""}
        libelle={t("affichage.renommerTitre", {
          nom: dialogue?.type === "locuteurRenommer" ? dialogue.nom : "",
        })}
        onFermer={() => setDialogue(null)}
        surRenommer={(vers) => {
          const d = dialogue;
          setDialogue(null);
          if (d?.type !== "locuteurRenommer" || vers === d.nom) return;
          void executer({ op: "rename_speaker", from: d.nom, to: vers });
          if (personne === d.nom) setPersonne(null);
        }}
      />
      <DialogueEtiquette
        ouvert={dialogue?.type === "etiquette"}
        onFermer={() => setDialogue(null)}
        surAjouter={(nouveaux) => {
          setDialogue(null);
          void modifierProjet(
            etiqueter(id, [...detail.tags, ...nouveaux]),
          ).then(tags.recharger);
        }}
      />
      <Dialogue
        ouvert={exports.apercu !== null}
        titre={t("export.apercuTitre")}
        texte={t("export.apercuAide")}
        annuler={t("fermer")}
        onFermer={exports.fermerApercu}
        confirmer={{
          libelle: t("export.copier"),
          action: () => void exports.copier(),
        }}
      >
        <pre className="max-h-[220px] select-text overflow-auto whitespace-pre-wrap rounded-controle bg-surface-repos p-moyen text-second text-encre-corps">
          {exports.apercu}
        </pre>
      </Dialogue>
    </div>
  );
};

/** A check or its place, so that the labels of a menu stay aligned. */
const Coche = ({ vrai }: { vrai: boolean }) =>
  vrai ? <Check size={12} aria-hidden="true" /> : <span className="w-[12px]" />;
