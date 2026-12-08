import { useId, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { AudioLines, Check, PersonStanding } from "lucide-react";
import type { Access, MacPermission } from "@/bindings";
import { Bandeau, Bouton, Groupe, Icone } from "@/ui";
import { BarreTitre } from "./BarreTitre";
import { Fond } from "./Shell";
import { necessaires, useAutorisationsMac } from "./useAutorisationsMac";

interface LigneProps {
  icone: ReactNode;
  titre: string;
  aide: string;
  /** What the right side shows when the permission is not granted. */
  action: ReactNode;
  acces: Access;
}

/**
 * One permission: glyph, name and why, then its state on the right. The
 * state is a live region, so a grant made in System Settings is announced.
 */
const Ligne = ({ icone, titre, aide, action, acces }: LigneProps) => {
  const { t } = useTranslation("reglages");
  const id = useId();
  return (
    <div
      role="group"
      aria-labelledby={`${id}-titre`}
      aria-describedby={`${id}-aide`}
      className="flex items-center gap-moyen px-large py-moyen"
    >
      <span
        aria-hidden="true"
        className="grid size-8 shrink-0 place-items-center rounded-icone bg-surface-repos text-encre-second"
      >
        {icone}
      </span>
      <span className="flex min-w-0 flex-1 flex-col gap-fin">
        <span id={`${id}-titre`} className="text-corps text-encre-titre">
          {titre}
        </span>
        <span id={`${id}-aide`} className="text-second text-encre-second">
          {aide}
        </span>
      </span>
      <span aria-live="polite" className="flex shrink-0 items-center">
        {acces === "granted" ? (
          <span className="flex h-controle items-center gap-serre text-second text-encre-second">
            <Check size={14} aria-hidden="true" />
            {t("accueil.permissions.accordee")}
          </span>
        ) : (
          action
        )}
      </span>
    </div>
  );
};

/**
 * macOS first launch, and any launch where the microphone or Accessibility
 * is missing: asks for each, in order, and lets the user through once both
 * are granted. The other apps' sound is optional: macOS asks for it at the
 * first meeting recording, so it only gets a button once refused.
 */
export const Autorisations = ({
  onTerminer,
}: {
  /** `pret`: the microphone and Accessibility are granted. */
  onTerminer: (pret: boolean) => void;
}) => {
  const { t } = useTranslation("reglages");
  const [erreur, setErreur] = useState<string | null>(null);
  const { etat, echec, accessibiliteDemandee, demander } = useAutorisationsMac(
    true,
    (message) => setErreur(t("accueil.permissions.demandeEchec", { message })),
  );
  const indicationId = useId();

  const pret = etat !== null && necessaires(etat);
  // Asked one after the other: the microphone's prompt first.
  const suivante: MacPermission | null = !etat
    ? null
    : etat.microphone !== "granted"
      ? "microphone"
      : etat.accessibility !== "granted"
        ? "accessibility"
        : null;

  const bouton = (permission: MacPermission, libelle: string) => (
    <Bouton
      variante="doux"
      // Accessibility waits for the microphone; the optional one never waits.
      disabled={
        permission !== "system_audio" &&
        suivante !== null &&
        suivante !== permission
      }
      onClick={() => {
        setErreur(null);
        void demander(permission);
      }}
    >
      {libelle}
    </Bouton>
  );

  const micro = etat?.microphone ?? "unknown";
  const accessibilite = etat?.accessibility ?? "unknown";
  const sonSysteme = etat?.system_audio ?? "unknown";

  return (
    <div className="relative isolate flex h-screen cursor-default select-none overflow-hidden text-corps text-encre-corps">
      <Fond />
      <BarreTitre />
      <main className="relative flex min-w-0 flex-1 overflow-y-auto pt-titre">
        <div className="m-auto flex w-full max-w-[560px] flex-col gap-page px-page py-bloc animate-ecran">
          <header className="flex flex-col gap-serre">
            <p className="text-legende uppercase text-encre-faible">
              {t("accueil.permissions.legende")}
            </p>
            <h1 className="text-titre-page text-encre-titre">
              {t("accueil.permissions.titre")}
            </h1>
            <p className="text-corps leading-[19px] text-encre-second">
              {t("accueil.permissions.texte")}
            </p>
          </header>

          {echec && <Bandeau message={t("accueil.permissions.echec")} />}
          {erreur && <Bandeau message={erreur} />}

          <Groupe titre={t("accueil.permissions.necessaires")}>
            <Ligne
              icone={<Icone symbole="mic" cote={16} />}
              titre={t("accueil.permissions.micro")}
              aide={
                micro === "denied"
                  ? t("accueil.permissions.microRefuse")
                  : t("accueil.permissions.microAide")
              }
              acces={micro}
              action={bouton(
                "microphone",
                micro === "not_asked"
                  ? t("accueil.permissions.autoriser")
                  : t("accueil.permissions.ouvrir"),
              )}
            />
            <Ligne
              icone={<PersonStanding size={16} strokeWidth={1.5} />}
              titre={t("accueil.permissions.accessibilite")}
              aide={
                accessibiliteDemandee
                  ? t("accueil.permissions.accessibiliteAttente")
                  : t("accueil.permissions.accessibiliteAide")
              }
              acces={accessibilite}
              action={bouton(
                "accessibility",
                accessibiliteDemandee
                  ? t("accueil.permissions.ouvrir")
                  : t("accueil.permissions.autoriser"),
              )}
            />
          </Groupe>

          <Groupe titre={t("accueil.permissions.facultatives")}>
            <Ligne
              icone={<AudioLines size={16} strokeWidth={1.5} />}
              titre={t("accueil.permissions.sonSysteme")}
              aide={
                sonSysteme === "denied"
                  ? t("accueil.permissions.sonSystemeRefuse")
                  : t("accueil.permissions.sonSystemeAide")
              }
              acces={sonSysteme}
              action={
                sonSysteme === "denied" ? (
                  bouton("system_audio", t("accueil.permissions.ouvrir"))
                ) : (
                  <span className="flex h-controle items-center text-second text-encre-faible">
                    {t("accueil.permissions.facultatif")}
                  </span>
                )
              }
            />
          </Groupe>

          <footer className="flex items-center gap-moyen pt-serre">
            <p
              id={indicationId}
              aria-live="polite"
              className="min-w-0 flex-1 text-second text-encre-second"
            >
              {pret
                ? t("accueil.permissions.pret")
                : t("accueil.permissions.bilan")}
            </p>
            {!pret && (
              <Bouton variante="fantome" onClick={() => onTerminer(false)}>
                {t("accueil.permissions.passer")}
              </Bouton>
            )}
            <Bouton
              variante="plein"
              disabled={!pret}
              aria-describedby={indicationId}
              onClick={() => onTerminer(true)}
            >
              {t("accueil.permissions.continuer")}
            </Bouton>
          </footer>
        </div>
      </main>
    </div>
  );
};
