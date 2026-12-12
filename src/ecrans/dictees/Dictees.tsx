import { save } from "@tauri-apps/plugin-dialog";
import { Search, Trash2, Undo2 } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { commands, events, type Dictation, type EngineState } from "@/bindings";
import {
  Bandeau,
  Bouton,
  Carte,
  ChampRecherche,
  Dialogue,
  EtatVide,
  Groupe,
  Icone,
  Legende,
  Menu,
  Page,
  Roue,
  type ElementMenu,
} from "@/ui";
import { useNavigation } from "@/app/navigation";
import { appeler, type Resultat } from "./appel";
import { DetailDictee } from "./DetailDictee";
import { LigneDictee } from "./LigneDictee";
import {
  ilYa,
  joursRestants,
  motsDe,
  parJour,
  retirer,
  titreJour,
} from "./liste";
import { useListeDictees } from "./useListeDictees";

/** The Mac's default, until the settings say otherwise (Reglages.joursCorbeille). */
const JOURS_CORBEILLE = 30;
/** The search waits for the typing to pause before asking Rust. */
const ATTENTE_RECHERCHE_MS = 250;

/**
 * Dictations screen (Mac: VueDictees in VuePrincipale.swift and VueHistorique):
 * the latest dictation in full, then the history grouped by day with its
 * search, its trash and its export.
 */
export const Dictees = () => {
  const { t, i18n } = useTranslation("dictees");
  const { t: tc } = useTranslation("commun");
  const [saisie, setSaisie] = useState("");
  const [recherche, setRecherche] = useState("");
  const [corbeilleOuverte, setCorbeilleOuverte] = useState(false);
  const [derniere, setDerniere] = useState<Dictation | null>(null);
  const [nbCorbeille, setNbCorbeille] = useState(0);
  const [joursCorbeille, setJoursCorbeille] = useState(JOURS_CORBEILLE);
  const [detail, setDetail] = useState<Dictation | null>(null);
  const [confirmation, setConfirmation] = useState<"tout" | "vider" | null>(
    null,
  );
  const [erreurAction, setErreurAction] = useState<string | null>(null);

  useEffect(() => {
    const attente = setTimeout(
      () => setRecherche(saisie.trim()),
      saisie.trim() === "" ? 0 : ATTENTE_RECHERCHE_MS,
    );
    return () => clearTimeout(attente);
  }, [saisie]);

  // The latest dictation and the trash count live outside the list: they do
  // not follow its search.
  const [erreurAnnexes, setErreurAnnexes] = useState<string | null>(null);
  const rafraichirAnnexes = useCallback(async () => {
    const lire = (trashed: boolean) =>
      appeler(
        commands.listDictations({
          search: null,
          trashed,
          cursor: null,
          limit: 1,
        }),
      );
    const [vivantes, corbeille] = await Promise.all([lire(false), lire(true)]);
    if (vivantes.ok) setDerniere(vivantes.data.entries[0] ?? null);
    if (corbeille.ok) setNbCorbeille(corbeille.data.total);
    const echec = [vivantes, corbeille].find((r) => !r.ok);
    setErreurAnnexes(echec && !echec.ok ? echec.message : null);
  }, []);

  const { liste, setListe, erreur, setErreur, plusEnCours, plus, recharger } =
    useListeDictees({ trashed: corbeilleOuverte, search: recherche }, () => {
      void rafraichirAnnexes();
    });

  useEffect(() => {
    void rafraichirAnnexes();
  }, [rafraichirAnnexes]);

  useEffect(() => {
    const lire = async () => {
      const r = await appeler(commands.getKlythiSettings());
      if (r.ok) setJoursCorbeille(r.data.dictation.trash_days);
      else setErreurAction(r.message);
    };
    void lire();
    const ecoute = events.klythiSettingsChanged.listen(() => void lire());
    return () => void ecoute.then((retirerEcoute) => retirerEcoute());
  }, []);

  // The engine's state: no model, or a model that did not load.
  const [moteur, setMoteur] = useState<EngineState | null>(null);
  useEffect(() => {
    const lire = async () => {
      const r = await appeler(commands.getEngineState());
      if (r.ok) setMoteur(r.data);
      else setErreurAction(r.message);
    };
    void lire();
    const ecoute = events.engineState.listen((e) => setMoteur(e.payload));
    return () => void ecoute.then((retirerEcoute) => retirerEcoute());
  }, []);

  /** Runs a command; its failure is shown, its success applied by `suite`. */
  const agir = async <T,>(
    commande: Promise<Resultat<T>>,
    suite: (data: T) => void,
  ) => {
    const r = await appeler(commande);
    if (r.ok) {
      setErreurAction(null);
      suite(r.data);
      void rafraichirAnnexes();
    } else setErreurAction(r.message);
  };

  const mettreALaCorbeille = (id: number) =>
    agir(commands.trashDictations([id]), () => {
      setListe((l) => (l ? retirer(l, id) : l));
      setDetail((d) => (d?.id === id ? null : d));
    });
  const restaurer = (id: number) =>
    agir(commands.restoreDictation(id), () =>
      setListe((l) => (l ? retirer(l, id) : l)),
    );
  const supprimerDefinitivement = (id: number) =>
    agir(commands.purgeDictation(id), () =>
      setListe((l) => (l ? retirer(l, id) : l)),
    );
  const copier = (id: number) =>
    agir(commands.copyDictation(id, false), () => {});

  const exporter = async (format: "txt" | "json") => {
    let chemin: string | null;
    try {
      chemin = await save({
        defaultPath: `klythi-historique.${format}`,
        filters: [{ name: format, extensions: [format] }],
      });
    } catch (e) {
      console.error("save dialog failed:", e);
      return setErreurAction(e instanceof Error ? e.message : String(e));
    }
    if (!chemin) return;
    await agir(
      commands.exportDictations(
        {
          search: recherche || null,
          trashed: false,
          cursor: null,
          limit: null,
        },
        format,
        chemin,
      ),
      () => {},
    );
  };

  const maintenant = new Date();
  const langue = i18n.language;
  const heure = (e: Dictation) =>
    new Intl.DateTimeFormat(langue, {
      hour: "2-digit",
      minute: "2-digit",
    }).format(new Date(e.timestamp * 1000));
  const groupes = useMemo(
    () => (liste && !corbeilleOuverte ? parJour(liste.entries) : []),
    [liste, corbeilleOuverte],
  );

  const total = liste?.total ?? 0;
  const elements: ElementMenu[] = [
    {
      libelle: corbeilleOuverte
        ? t("voirDictees")
        : t("voirCorbeille", { count: nbCorbeille }),
      action: () => setCorbeilleOuverte((o) => !o),
    },
    ...(corbeilleOuverte
      ? [
          {
            libelle: t("viderCorbeille"),
            action: () => setConfirmation("vider"),
            desactive: nbCorbeille === 0,
          },
        ]
      : [
          ...(["txt", "json"] as const).map((format) => ({
            libelle: t("exporter", { count: total, format }),
            action: () => void exporter(format),
            desactive: total === 0,
          })),
          {
            libelle: t("toutMettreCorbeille"),
            action: () => setConfirmation("tout"),
            desactive: !derniere,
          },
        ]),
  ];

  // No model to dictate with, or one that did not load: say so, and lead to
  // Models.
  const etatMoteur = moteur?.status.state;
  const alerteMoteur =
    etatMoteur === "missing"
      ? t("sansModele.message")
      : etatMoteur === "failed"
        ? t("echecModele.message")
        : null;
  const aller = useNavigation((s) => s.aller);

  const message = erreur ?? erreurAction ?? erreurAnnexes;
  const rechercheVide = liste !== null && liste.total === 0 && recherche !== "";

  return (
    <Page
      titre={tc("rubriques.dictees.titre")}
      sousTitre={tc("rubriques.dictees.sousTitre")}
    >
      {derniere && (
        <DerniereDictee
          entree={derniere}
          langue={langue}
          surCopier={() => void copier(derniere.id)}
          surDetails={() => setDetail(derniere)}
        />
      )}

      <div className="flex items-center justify-between gap-petit">
        <ChampRecherche valeur={saisie} onChange={setSaisie} />
        <Menu titre={t("actions")} elements={elements} alignement="droite" />
      </div>

      {alerteMoteur && (
        <Bandeau
          message={alerteMoteur}
          actions={
            <Bouton onClick={() => aller("modeles")}>
              {t("sansModele.action")}
            </Bouton>
          }
        />
      )}

      {message && (
        <Bandeau
          message={message}
          actions={
            <Bouton
              onClick={() => {
                setErreurAction(null);
                setErreur(null);
                void recharger();
                void rafraichirAnnexes();
              }}
            >
              {t("reessayer")}
            </Bouton>
          }
        />
      )}

      {liste === null ? (
        !erreur && (
          <div className="flex justify-center py-bloc">
            <Roue cote={18} libelle={t("chargement")} />
          </div>
        )
      ) : corbeilleOuverte ? (
        liste.entries.length === 0 && !rechercheVide ? (
          <EtatVide
            titre={t("corbeille.vide.titre")}
            texte={t("corbeille.vide.texte", { count: joursCorbeille })}
            icone={<Trash2 size={28} aria-hidden="true" />}
          />
        ) : rechercheVide ? (
          <AucunResultat recherche={recherche} />
        ) : (
          <Groupe titre={t("corbeille.groupe")}>
            {liste.entries.map((e) => {
              const jours = joursRestants(
                e.deleted_at,
                joursCorbeille,
                Date.now() / 1000,
              );
              return (
                <div
                  key={e.id}
                  className="flex items-start gap-moyen px-large py-moyen"
                >
                  <div className="flex min-w-0 flex-1 flex-col gap-serre">
                    <p className="line-clamp-3 text-corps text-encre-corps">
                      {e.text}
                    </p>
                    <p className="text-corps text-encre-second">
                      {t("corbeille.efface", { count: jours })}
                    </p>
                  </div>
                  <Bouton
                    variante="icone"
                    aria-label={t("corbeille.restaurer")}
                    title={t("corbeille.restaurerAide")}
                    onClick={() => void restaurer(e.id)}
                    icone={<Undo2 size={14} aria-hidden="true" />}
                  />
                  <Bouton
                    variante="icone"
                    aria-label={t("corbeille.supprimerDefinitivement")}
                    title={t("corbeille.supprimerDefinitivement")}
                    onClick={() => void supprimerDefinitivement(e.id)}
                    icone={<Trash2 size={14} aria-hidden="true" />}
                  />
                </div>
              );
            })}
          </Groupe>
        )
      ) : rechercheVide ? (
        <AucunResultat recherche={recherche} />
      ) : liste.entries.length === 0 ? (
        <EtatVide
          titre={t("vide.titre")}
          texte={t("vide.texte")}
          icone={<Icone symbole="waveform" cote={28} />}
        />
      ) : (
        groupes.map((groupe) => (
          <Groupe
            key={groupe.cle}
            titre={titreJour(groupe.jour, maintenant, langue, {
              aujourdhui: t("jours.aujourdhui"),
              hier: t("jours.hier"),
            })}
          >
            {groupe.entries.map((e) => (
              <LigneDictee
                key={e.id}
                entree={e}
                heure={heure(e)}
                surOuvrir={() => setDetail(e)}
                surCopier={() => void copier(e.id)}
                surSupprimer={() => void mettreALaCorbeille(e.id)}
              />
            ))}
          </Groupe>
        ))
      )}

      {liste?.next != null && (
        <div className="flex justify-center">
          <Bouton disabled={plusEnCours} onClick={() => void plus()}>
            {plusEnCours && <Roue libelle={t("chargementPlus")} />}
            {t("afficherPlus")}
          </Bouton>
        </div>
      )}

      {detail && (
        <DetailDictee
          entree={detail}
          surFermer={() => setDetail(null)}
          surSupprimer={() => void mettreALaCorbeille(detail.id)}
          surRemplace={(e) => {
            setDetail(e);
            setListe((l) =>
              l
                ? {
                    ...l,
                    entries: l.entries.map((x) => (x.id === e.id ? e : x)),
                  }
                : l,
            );
            void rafraichirAnnexes();
          }}
          surErreur={setErreurAction}
        />
      )}

      <Dialogue
        ouvert={confirmation === "tout"}
        titre={t("confirmer.toutTitre")}
        texte={t("confirmer.toutTexte", { count: joursCorbeille })}
        annuler={t("confirmer.annuler")}
        onFermer={() => setConfirmation(null)}
        confirmer={{
          libelle: t("confirmer.toutAction", { count: total }),
          action: () => {
            setConfirmation(null);
            void agir(commands.trashAllDictations(), () => {
              setListe((l) =>
                l && !corbeilleOuverte
                  ? { entries: [], total: 0, next: null }
                  : l,
              );
            });
          },
        }}
      />
      <Dialogue
        ouvert={confirmation === "vider"}
        titre={t("confirmer.viderTitre")}
        texte={t("confirmer.viderTexte")}
        annuler={t("confirmer.annuler")}
        onFermer={() => setConfirmation(null)}
        confirmer={{
          libelle: t("confirmer.viderAction", { count: nbCorbeille }),
          action: () => {
            setConfirmation(null);
            void agir(commands.emptyDictationTrash(), () => {
              setListe((l) =>
                l && corbeilleOuverte
                  ? { entries: [], total: 0, next: null }
                  : l,
              );
            });
          },
        }}
      />
    </Page>
  );
};

const AucunResultat = ({ recherche }: { recherche: string }) => {
  const { t } = useTranslation("dictees");
  return (
    <EtatVide
      titre={t("aucunResultat.titre", { recherche })}
      texte={t("aucunResultat.texte")}
      icone={<Search size={28} aria-hidden="true" />}
    />
  );
};

/** The latest dictation in full, to reread or copy right after speaking. */
const DerniereDictee = ({
  entree,
  langue,
  surCopier,
  surDetails,
}: {
  entree: Dictation;
  langue: string;
  surCopier: () => void;
  surDetails: () => void;
}) => {
  const { t } = useTranslation("dictees");
  const { valeur, unite } = ilYa(Date.now() / 1000 - entree.timestamp);
  return (
    <Carte>
      <div className="flex flex-col gap-moyen">
        <div className="flex items-center gap-petit">
          <Legende>{t("derniere.legende")}</Legende>
          {entree.app_name && (
            <>
              <span aria-hidden="true" className="text-encre-eteinte">
                ·
              </span>
              <span className="text-second text-encre-second">
                {entree.app_name}
              </span>
            </>
          )}
          <span className="flex-1" />
          <span className="text-second text-encre-second">
            {new Intl.RelativeTimeFormat(langue, { numeric: "always" }).format(
              valeur,
              unite,
            )}
          </span>
          <span className="text-second text-encre-second tabular-nums">
            {t("derniere.mots", { count: motsDe(entree.text) })}
          </span>
        </div>
        <p className="select-text whitespace-pre-wrap text-corps leading-[22px] text-encre-carte">
          {entree.text}
        </p>
        <div className="flex gap-moyen">
          <Bouton onClick={surCopier}>{t("derniere.copier")}</Bouton>
          <Bouton onClick={surDetails}>{t("derniere.details")}</Bouton>
        </div>
      </div>
    </Carte>
  );
};
