/* The gallery is a developer page (`/?galerie` under VITE_MOCK=1), never
   shipped: its sample text is not interface text and stays out of i18n. */
/* eslint-disable i18next/no-literal-string */
import React, { useState } from "react";
import ReactDOM from "react-dom/client";
import { Plus, Search } from "lucide-react";
import "../App.css";
import "../i18n";
import {
  Bandeau,
  BarreDouce,
  Bouton,
  Carte,
  ChampRecherche,
  ChampTexte,
  Dialogue,
  EntetePage,
  EtatVide,
  Groupe,
  Icone,
  Interrupteur,
  Legende,
  Menu,
  Onglets,
  Page,
  Rangee,
  Roue,
  Selecteur,
  SYMBOLES,
  Touche,
  Touches,
  ZoneTexte,
} from "@/ui";

const Section = ({
  titre,
  children,
}: {
  titre: string;
  children: React.ReactNode;
}) => (
  <section data-galerie={titre} className="flex flex-col gap-petit">
    <Legende>{titre}</Legende>
    {children}
  </section>
);

const Ligne = ({ children }: { children: React.ReactNode }) => (
  <div className="flex flex-wrap items-center gap-petit">{children}</div>
);

const Galerie = () => {
  const [recherche, setRecherche] = useState("réunion");
  const [vide, setVide] = useState("");
  const [actif, setActif] = useState(true);
  const [inactif, setInactif] = useState(false);
  const [langue, setLangue] = useState("fr");
  const [onglet, setOnglet] = useState("general");
  const [dialogue, setDialogue] = useState(false);

  return (
    <div className="flex h-screen bg-fond-obsidienne text-corps text-encre-corps">
      <main className="min-w-0 flex-1">
        <Page
          titre="Galerie"
          sousTitre="Chaque primitive de src/ui dans chacun de ses états, sur le fond de l'app."
          actions={
            <>
              <ChampRecherche
                valeur={recherche}
                onChange={setRecherche}
                largeur={180}
              />
              <Bouton
                icone={<Plus size={14} aria-hidden="true" />}
                variante="plein"
              >
                Action principale
              </Bouton>
            </>
          }
        >
          <Section titre="Bouton">
            <Ligne>
              <Bouton>Doux</Bouton>
              <Bouton variante="fantome">Fantôme</Bouton>
              <Bouton
                variante="icone"
                aria-label="Rechercher"
                icone={<Search size={14} aria-hidden="true" />}
              />
              <Bouton disabled>Doux désactivé</Bouton>
              <Bouton variante="fantome" disabled>
                Fantôme désactivé
              </Bouton>
            </Ligne>
            <p className="text-second text-encre-second">
              Le bouton plein n'apparaît qu'une fois par en-tête : il est dans
              celui de la galerie et dans le dialogue.
            </p>
          </Section>

          <Section titre="ChampRecherche, ChampTexte">
            <Ligne>
              <ChampRecherche valeur={vide} onChange={setVide} />
              <ChampRecherche
                valeur={recherche}
                onChange={setRecherche}
                invite="Rechercher une réunion"
              />
            </Ligne>
            <Ligne>
              <ChampTexte
                aria-label="Titre"
                placeholder="Titre de la réunion"
                className="w-[220px]"
              />
              <ChampTexte
                aria-label="Durée"
                defaultValue="12a"
                invalide
                className="w-[120px]"
              />
              <ChampTexte
                aria-label="Désactivé"
                defaultValue="Verrouillé"
                disabled
                className="w-[160px]"
              />
            </Ligne>
            <ZoneTexte
              aria-label="Notes"
              defaultValue="Une note sur deux lignes, pour voir la zone de texte."
              rows={2}
            />
          </Section>

          <Section titre="Groupe, Rangee, Interrupteur, Selecteur">
            <Groupe
              titre="Dictée"
              note="Une note sous le groupe explique ce qui n'a pas sa place dans une rangée."
            >
              <Rangee
                libelle="Son de début et de fin"
                aide="Un son court quand la dictée commence."
              >
                <Interrupteur actif={actif} onChange={setActif} />
              </Rangee>
              <Rangee libelle="Coller automatiquement">
                <Interrupteur actif={inactif} onChange={setInactif} />
              </Rangee>
              <Rangee libelle="Langue de la dictée">
                <Selecteur
                  aria-label="Langue de la dictée"
                  valeur={langue}
                  onChange={setLangue}
                  options={[
                    { valeur: "fr", libelle: "Français" },
                    { valeur: "en", libelle: "Anglais" },
                  ]}
                />
              </Rangee>
              <Rangee
                libelle="Option indisponible"
                aide="Désactivée avec son contrôle."
                desactive
              >
                <Interrupteur
                  actif={false}
                  onChange={() => undefined}
                  disabled
                />
              </Rangee>
              <Rangee libelle="Téléchargement du modèle" libre>
                <BarreDouce
                  libelle="Parakeet V3"
                  valeur={0.42}
                  detail="270 Mo sur 640"
                />
              </Rangee>
            </Groupe>
          </Section>

          <Section titre="Onglets, Menu">
            <Ligne>
              <Onglets
                aria-label="Sections"
                valeur={onglet}
                onChange={setOnglet}
                options={[
                  { valeur: "general", libelle: "Général" },
                  { valeur: "avance", libelle: "Avancé" },
                  { valeur: "apropos", libelle: "À propos" },
                ]}
              />
              <Menu
                titre="Exporter"
                elements={[
                  { libelle: "Texte brut", action: () => undefined },
                  { libelle: "Markdown", action: () => undefined },
                  {
                    libelle: "Sous-titres",
                    action: () => undefined,
                    desactive: true,
                  },
                ]}
              />
              <Menu
                titre="Plus d'actions"
                icone={<Icone symbole="ellipsis.circle" />}
                alignement="droite"
                elements={[{ libelle: "Renommer", action: () => undefined }]}
              />
            </Ligne>
          </Section>

          <Section titre="Bandeau">
            <Bandeau
              message="Le micro n'est pas accessible."
              actions={<Bouton>Ouvrir les réglages</Bouton>}
            />
            <Bandeau message="Un bandeau sans action." />
          </Section>

          <Section titre="Touche, Roue, BarreDouce">
            <Ligne>
              <Touche libelle="Ctrl" />
              <Touches libelle="Ctrl+Maj+Espace" />
              <Touches libelle="⇧⌘Espace" />
            </Ligne>
            <Ligne>
              <Roue />
              <Roue cote={20} />
              <BarreDouce libelle="Transcription en cours" />
            </Ligne>
            <BarreDouce
              libelle="Transcription"
              valeur={0.7}
              detail="3 min restantes"
            />
          </Section>

          <Section titre="Carte, EtatVide">
            <Carte>
              <h3 className="text-titre-section text-encre-carte">Une carte</h3>
              <p className="text-corps text-encre-second">
                Surface taillée, grand rayon, contenu à gauche.
              </p>
            </Carte>
            <Carte marge={false}>
              <EtatVide
                titre="Aucune transcription"
                texte="Glissez un fichier audio ou vidéo dans la fenêtre."
                icone={<Icone symbole="doc.text" cote={28} />}
                actions={<Bouton>Choisir un fichier</Bouton>}
              />
            </Carte>
          </Section>

          <Section titre="Dialogue">
            <Ligne>
              <Bouton onClick={() => setDialogue(true)}>
                Ouvrir le dialogue
              </Bouton>
            </Ligne>
            <Dialogue
              ouvert={dialogue}
              titre="Supprimer la réunion ?"
              texte="L'enregistrement et son compte rendu partent à la corbeille."
              confirmer={{
                libelle: "Supprimer",
                action: () => setDialogue(false),
              }}
              annuler="Annuler"
              onFermer={() => setDialogue(false)}
            />
          </Section>

          <Section titre="Icone">
            <div className="grid grid-cols-[repeat(auto-fill,minmax(120px,1fr))] gap-petit">
              {SYMBOLES.map((symbole) => (
                <div
                  key={symbole}
                  className="flex items-center gap-petit text-mention text-encre-second"
                >
                  <Icone symbole={symbole} className="text-encre-corps" />
                  {symbole}
                </div>
              ))}
            </div>
          </Section>

          <Section titre="EntetePage avec retour">
            <Carte marge={false}>
              <EntetePage
                titre="Point hebdomadaire"
                sousTitre="26 novembre, 31 min"
                retour={{ libelle: "Réunions", action: () => undefined }}
                actions={<Bouton>Exporter</Bouton>}
              />
            </Carte>
          </Section>
        </Page>
      </main>
    </div>
  );
};

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <Galerie />
  </React.StrictMode>,
);
