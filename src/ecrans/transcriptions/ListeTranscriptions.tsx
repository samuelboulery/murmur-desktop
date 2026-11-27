import { Search } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { LibraryQuery, ProjectKind } from "@/bindings";
import { useNavigation } from "@/app/navigation";
import {
  Bandeau,
  Bouton,
  ChampRecherche,
  Dialogue,
  EtatVide,
  Groupe,
  Icone,
  Onglets,
  Page,
  Roue,
  Selecteur,
} from "@/ui";
import {
  basculerTag,
  etiqueter,
  mettreALaCorbeille,
  renommer,
  reveler,
} from "./actionsProjet";
import type { Reponse } from "./appel";
import { DialogueEtiquette, DialogueRenommer } from "./DialoguesProjet";
import { FileEnCours } from "./FileEnCours";
import { choisir, mettreEnFile } from "./fichiers";
import { LigneProjet } from "./LigneProjet";
import { dureeTotale, totalSecondes } from "./logique";
import { useBibliotheque } from "./useBibliotheque";
import { useFilesJobs } from "./useFilesJobs";

type Type = "transcription" | "meeting" | "tout";
type Tri = "modified" | "created" | "title";

/**
 * The library of transcribed files (Mac: VueBibliotheque in Bibliotheque.swift
 * under the header of VueFichiers): search, filters, the queue, the list.
 */
export const ListeTranscriptions = () => {
  const { t } = useTranslation("transcriptions");
  const { t: tc } = useTranslation("commun");
  const ouvrir = useNavigation((s) => s.ouvrir);
  const [saisie, setSaisie] = useState("");
  const [recherche, setRecherche] = useState("");
  const [type, setType] = useState<Type>("transcription");
  const [favoris, setFavoris] = useState(false);
  const [tag, setTag] = useState("");
  const [tri, setTri] = useState<Tri>("modified");
  const [erreurAction, setErreurAction] = useState<string | null>(null);
  const [renommage, setRenommage] = useState<{
    id: string;
    titre: string;
  } | null>(null);
  const [etiquetage, setEtiquetage] = useState<string | null>(null);
  const [corbeille, setCorbeille] = useState<{
    id: string;
    titre: string;
  } | null>(null);

  useEffect(() => {
    const attente = setTimeout(
      () => setRecherche(saisie.trim()),
      saisie.trim() === "" ? 0 : 250,
    );
    return () => clearTimeout(attente);
  }, [saisie]);

  const kind: ProjectKind | null = type === "tout" ? null : type;
  const requete: LibraryQuery = {
    search: recherche || null,
    kind,
    tag: tag || null,
    favorites_only: favoris,
    sort: tri,
  };
  const { liste, tags, erreur, setErreur, recharger } =
    useBibliotheque(requete);
  const files = useFilesJobs();
  // A tag no project carries any more must not keep an empty list.
  const tagActif = tags.includes(tag) ? tag : "";

  const lancer = async (multiple: boolean, pistes: boolean) => {
    const choix = await choisir(multiple, t("fichiers.filtre"));
    if ("erreur" in choix) return setErreurAction(choix.erreur);
    if (choix.chemins.length === 0) return;
    setErreurAction(await mettreEnFile(choix.chemins, pistes));
  };

  const agir = async (suite: Promise<Reponse<unknown>>) => {
    const r = await suite;
    if (r.ok) {
      setErreurAction(null);
      void recharger();
    } else setErreurAction(r.message);
  };

  const message = erreur ?? erreurAction ?? files.erreur;
  const filtre =
    recherche !== "" || favoris || tagActif !== "" || type !== "transcription";
  const total = liste ? totalSecondes(liste) : 0;

  return (
    <Page
      large
      titre={tc("rubriques.transcriptions.titre")}
      sousTitre={tc("rubriques.transcriptions.sousTitre")}
      actions={
        <>
          <Bouton
            icone={<Icone symbole="person.2" cote={14} />}
            title={t("fichiers.pistesAide")}
            onClick={() => void lancer(true, true)}
          >
            {t("fichiers.pistes")}
          </Bouton>
          <Bouton
            variante="plein"
            title={t("fichiers.choisirAide")}
            onClick={() => void lancer(true, false)}
          >
            {t("fichiers.choisir")}
          </Bouton>
        </>
      }
    >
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

      <FileEnCours
        jobs={files.jobs}
        surAnnuler={(id) => void files.annuler(id)}
        surRetirer={(id) => void files.retirer(id)}
        surOuvrir={(projet, job) => {
          void files.retirer(job);
          ouvrir(projet);
        }}
      />

      <div className="flex flex-wrap items-center gap-petit">
        <ChampRecherche
          valeur={saisie}
          onChange={setSaisie}
          invite={t("rechercheInvite")}
          largeur={200}
        />
        <Onglets
          aria-label={t("filtres.vue")}
          valeur={favoris ? "favoris" : "tout"}
          onChange={(v) => setFavoris(v === "favoris")}
          options={[
            { valeur: "tout", libelle: t("filtres.tout") },
            { valeur: "favoris", libelle: t("filtres.favoris") },
          ]}
        />
        <Selecteur<Type>
          aria-label={t("filtres.type")}
          largeur={130}
          valeur={type}
          onChange={setType}
          options={[
            { valeur: "transcription", libelle: t("filtres.fichiers") },
            { valeur: "meeting", libelle: t("filtres.reunions") },
            { valeur: "tout", libelle: t("filtres.tousTypes") },
          ]}
        />
        {tags.length > 0 && (
          <Selecteur<string>
            aria-label={t("filtres.etiquette")}
            largeur={140}
            valeur={tagActif}
            onChange={setTag}
            options={[
              { valeur: "", libelle: t("filtres.etiquettes") },
              ...tags.map((x) => ({ valeur: x, libelle: x })),
            ]}
          />
        )}
        <span className="flex-1" />
        <Selecteur<Tri>
          aria-label={t("tri.titre")}
          largeur={120}
          valeur={tri}
          onChange={setTri}
          options={[
            { valeur: "modified", libelle: t("tri.modified") },
            { valeur: "created", libelle: t("tri.created") },
            { valeur: "title", libelle: t("tri.title") },
          ]}
        />
      </div>

      {liste === null ? (
        !erreur && (
          <div className="flex justify-center py-bloc">
            <Roue cote={18} libelle={t("chargement")} />
          </div>
        )
      ) : liste.length === 0 ? (
        filtre ? (
          <EtatVide
            titre={t("aucunResultat.titre")}
            texte={t("aucunResultat.texte")}
            icone={<Search size={28} aria-hidden="true" />}
          />
        ) : (
          <EtatVide
            titre={t("vide.titre")}
            texte={t("vide.texte")}
            icone={<Icone symbole="waveform" cote={28} />}
          />
        )
      ) : (
        <Groupe
          titre={
            t("decompte", { count: liste.length }) +
            (total >= 60 ? `, ${dureeTotale(total)}` : "")
          }
        >
          {liste.map((p) => (
            <LigneProjet
              key={p.id}
              projet={p}
              tagsConnus={tags}
              surOuvrir={() => ouvrir(p.id)}
              surRenommer={() => setRenommage({ id: p.id, titre: p.title })}
              surNouvelleEtiquette={() => setEtiquetage(p.id)}
              surBasculerTag={(x) =>
                void agir(etiqueter(p.id, basculerTag(p.tags, x)))
              }
              surReveler={() => void agir(reveler(p.id))}
              surCorbeille={() => setCorbeille({ id: p.id, titre: p.title })}
            />
          ))}
        </Groupe>
      )}

      <DialogueRenommer
        ouvert={renommage !== null}
        titre={renommage?.titre ?? ""}
        onFermer={() => setRenommage(null)}
        surRenommer={(titre) => {
          const id = renommage?.id;
          setRenommage(null);
          if (id) void agir(renommer(id, titre));
        }}
      />
      <DialogueEtiquette
        ouvert={etiquetage !== null}
        onFermer={() => setEtiquetage(null)}
        surAjouter={(nouveaux) => {
          const p = liste?.find((x) => x.id === etiquetage);
          setEtiquetage(null);
          if (p) void agir(etiqueter(p.id, [...p.tags, ...nouveaux]));
        }}
      />
      <Dialogue
        ouvert={corbeille !== null}
        titre={t("corbeille.titre", { titre: corbeille?.titre ?? "" })}
        texte={t("corbeille.texte")}
        annuler={t("annuler")}
        onFermer={() => setCorbeille(null)}
        confirmer={{
          libelle: t("corbeille.action"),
          action: () => {
            const id = corbeille?.id;
            setCorbeille(null);
            if (id) void agir(mettreALaCorbeille(id));
          },
        }}
      />
    </Page>
  );
};
