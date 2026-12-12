import { Pencil, Search, Trash2 } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  commands,
  events,
  type MeetingListItem,
  type KlythiSettings,
} from "@/bindings";
import { useNavigation } from "@/app/navigation";
import {
  Bandeau,
  Bouton,
  ChampRecherche,
  EtatVide,
  Groupe,
  Icone,
  Menu,
  Page,
  Roue,
} from "@/ui";
import { appeler, lire } from "./appel";
import { DialogueRenommer, DialogueSupprimer } from "./Dialogues";
import {
  CarteEnregistrement,
  DialogueEnregistrer,
  Traitements,
} from "./Enregistrement";
import { libelleErreur } from "./erreurs";
import { duree, parJour, titreJour } from "./liste";
import { QuestionATous } from "./QuestionATous";
import { useEtatReunions } from "./useEtat";

const ATTENTE_RECHERCHE_MS = 250;

/**
 * Meetings list (Mac: VueReunions in Reunions.swift, and the recording window
 * of VueEnregistrement): recording, jobs, then the meetings by day.
 */
export const ListeReunions = () => {
  const { t, i18n } = useTranslation("reunions");
  const { t: tc } = useTranslation("commun");
  const ouvrir = useNavigation((s) => s.ouvrir);
  const { etat, erreur: erreurEtat } = useEtatReunions();
  const [saisie, setSaisie] = useState("");
  const [recherche, setRecherche] = useState("");
  const [reunions, setReunions] = useState<MeetingListItem[] | null>(null);
  // The library holds meetings, whatever the search shows: the search field
  // and the question stay mounted (and keep their text) while a search that
  // found nothing is cleared.
  const [peuplee, setPeuplee] = useState(false);
  const [erreur, setErreur] = useState<string | null>(null);
  const [erreurAction, setErreurAction] = useState<string | null>(null);
  const [reglages, setReglages] = useState<KlythiSettings | null>(null);
  const [enregistrer, setEnregistrer] = useState(false);
  const [aRenommer, setARenommer] = useState<MeetingListItem | null>(null);
  const [aSupprimer, setASupprimer] = useState<MeetingListItem | null>(null);

  useEffect(() => {
    const attente = setTimeout(
      () => setRecherche(saisie.trim()),
      saisie.trim() === "" ? 0 : ATTENTE_RECHERCHE_MS,
    );
    return () => clearTimeout(attente);
  }, [saisie]);

  const revision = etat?.revision ?? null;
  const recharger = useCallback(async () => {
    const r = await lire(commands.listMeetings(recherche));
    if (r.ok) {
      setReunions(r.data);
      if (r.data.length > 0) setPeuplee(true);
      else if (recherche === "") setPeuplee(false);
      setErreur(null);
    } else setErreur(libelleErreur(t, r));
  }, [recherche, t]);
  useEffect(() => {
    void recharger();
    // The library changed under us (a job ended, a rename): read it again.
  }, [recharger, revision]);

  const lireReglages = useCallback(async () => {
    const r = await appeler(commands.getKlythiSettings());
    if (r.ok) setReglages(r.data);
    else setErreurAction(libelleErreur(t, r));
  }, [t]);
  useEffect(() => {
    void lireReglages();
    const ecoute = events.klythiSettingsChanged.listen(
      () => void lireReglages(),
    );
    return () => void ecoute.then((retirer) => retirer());
  }, [lireReglages]);

  const proposerDetection = async () => {
    if (!reglages) return;
    const r = await appeler(
      commands.setKlythiSettings({
        ...reglages,
        meeting: { ...reglages.meeting, detect_calls: true },
      }),
    );
    if (r.ok) setReglages(r.data);
    else setErreurAction(libelleErreur(t, r));
  };

  const renommer = async (item: MeetingListItem, titre: string) => {
    setARenommer(null);
    const r = await appeler(commands.renameMeeting(item.id, titre));
    if (r.ok) void recharger();
    else setErreurAction(libelleErreur(t, r));
  };
  const supprimer = async (item: MeetingListItem) => {
    setASupprimer(null);
    const r = await appeler(commands.deleteMeeting(item.id));
    if (r.ok) void recharger();
    else setErreurAction(libelleErreur(t, r));
  };
  const ouvrirDossier = async () => {
    const r = await appeler(commands.openMeetingRecordingsFolder());
    if (!r.ok) setErreurAction(libelleErreur(t, r));
  };

  const langue = i18n.language;
  const maintenant = new Date();
  const groupes = useMemo(() => parJour(reunions ?? []), [reunions]);
  const enregistrement = etat?.recording ?? null;
  const detecte = reglages?.meeting.detect_calls ?? false;
  const message = erreur ?? erreurAction ?? erreurEtat;
  const heure = (iso: string) =>
    new Intl.DateTimeFormat(langue, {
      hour: "2-digit",
      minute: "2-digit",
    }).format(new Date(iso));
  const sousTitre = (r: MeetingListItem) =>
    [
      r.duration_secs !== null ? duree(r.duration_secs) : null,
      r.actions_left > 0 ? t("sous.actions", { count: r.actions_left }) : null,
      r.has_summary ? null : t("sous.sansCompteRendu"),
    ]
      .filter(Boolean)
      .join(" · ");
  const sansReunion = reunions !== null && reunions.length === 0;
  const rechercheVide = sansReunion && recherche !== "";

  return (
    <Page
      titre={tc("rubriques.reunions.titre")}
      sousTitre={tc("rubriques.reunions.sousTitre")}
      actions={
        enregistrement ? undefined : (
          <Bouton variante="plein" onClick={() => setEnregistrer(true)}>
            {t("enregistrer")}
          </Bouton>
        )
      }
    >
      {enregistrement && (
        <CarteEnregistrement
          enregistrement={enregistrement}
          traitementAuto={reglages?.meeting.process_after_stop ?? true}
          surErreur={setErreurAction}
        />
      )}
      {etat && etat.jobs.length > 0 && (
        <Traitements jobs={etat.jobs} surErreur={setErreurAction} />
      )}

      {peuplee || recherche !== "" ? (
        <>
          <div className="flex items-center justify-between gap-petit">
            <ChampRecherche
              valeur={saisie}
              onChange={setSaisie}
              invite={t("recherche")}
            />
            <Menu
              titre={t("actions")}
              alignement="droite"
              elements={[
                {
                  libelle: t("ouvrirDossier"),
                  action: () => void ouvrirDossier(),
                },
              ]}
            />
          </div>
          <QuestionATous surOuvrir={ouvrir} />
        </>
      ) : null}

      {message && (
        <Bandeau
          message={message}
          actions={
            <Bouton
              onClick={() => {
                setErreur(null);
                setErreurAction(null);
                void recharger();
              }}
            >
              {t("reessayer")}
            </Bouton>
          }
        />
      )}

      {reunions === null ? (
        !erreur && (
          <div className="flex justify-center py-bloc">
            <Roue cote={18} libelle={t("chargement")} />
          </div>
        )
      ) : rechercheVide ? (
        <EtatVide
          titre={t("aucunResultat.titre", { recherche })}
          texte={t("aucunResultat.texte")}
          icone={<Search size={28} aria-hidden="true" />}
        />
      ) : sansReunion && !peuplee ? (
        !erreur && (
          <EtatVide
            titre={t("vide.titre")}
            texte={detecte ? t("vide.texteDetecte") : t("vide.texte")}
            icone={<Icone symbole="person.2" cote={28} />}
            actions={
              <>
                {!enregistrement && (
                  <Bouton onClick={() => setEnregistrer(true)}>
                    {t("vide.enregistrer")}
                  </Bouton>
                )}
                {!detecte && reglages && (
                  <Bouton onClick={() => void proposerDetection()}>
                    {t("vide.proposer")}
                  </Bouton>
                )}
              </>
            }
          />
        )
      ) : (
        groupes.map((groupe) => (
          <Groupe
            key={groupe.cle}
            titre={titreJour(groupe.jour, maintenant, langue, {
              aujourdhui: t("jours.aujourdhui"),
              hier: t("jours.hier"),
            })}
          >
            {groupe.reunions.map((r) => (
              <div key={r.id} className="group relative">
                <button
                  type="button"
                  onClick={() => ouvrir(r.id)}
                  aria-label={t("ligne.ouvrir", {
                    titre: r.title || t("sansTitre"),
                    heure: heure(r.started_at),
                  })}
                  className="focus-contour mouvement-doux flex min-h-[48px] w-full cursor-pointer items-baseline gap-moyen rounded-carte px-large py-moyen text-left transition-colors hover:bg-surface-effleuree"
                >
                  <span className="w-[40px] shrink-0 text-second tabular-nums text-encre-faible">
                    {heure(r.started_at)}
                  </span>
                  <span className="flex min-w-0 flex-1 flex-col gap-fin">
                    <span className="truncate text-corps text-encre-corps">
                      {r.title || t("sansTitre")}
                    </span>
                    <span className="truncate text-second text-encre-faible">
                      {sousTitre(r)}
                    </span>
                  </span>
                </button>
                <div className="surface-taillee pointer-events-none absolute inset-y-0 right-0 flex items-center gap-petit rounded-r-carte border-0 pr-moyen pl-large opacity-0 group-focus-within:pointer-events-auto group-focus-within:opacity-100 group-hover:pointer-events-auto group-hover:opacity-100 mouvement-doux transition-opacity">
                  <Bouton
                    variante="icone"
                    aria-label={t("ligne.renommer")}
                    title={t("ligne.renommer")}
                    onClick={() => setARenommer(r)}
                    icone={<Pencil size={14} aria-hidden="true" />}
                  />
                  <Bouton
                    variante="icone"
                    aria-label={t("ligne.supprimer")}
                    title={t("ligne.supprimer")}
                    onClick={() => setASupprimer(r)}
                    icone={<Trash2 size={14} aria-hidden="true" />}
                  />
                </div>
              </div>
            ))}
          </Groupe>
        ))
      )}

      <DialogueEnregistrer
        ouvert={enregistrer}
        surFermer={() => setEnregistrer(false)}
        surDemarre={() => setEnregistrer(false)}
      />
      <DialogueRenommer
        titre={aRenommer?.title ?? ""}
        ouvert={aRenommer !== null}
        surFermer={() => setARenommer(null)}
        surRenommer={(titre) => aRenommer && void renommer(aRenommer, titre)}
      />
      <DialogueSupprimer
        titre={aSupprimer?.title ?? ""}
        ouvert={aSupprimer !== null}
        surFermer={() => setASupprimer(null)}
        surSupprimer={() => aSupprimer && void supprimer(aSupprimer)}
      />
    </Page>
  );
};
