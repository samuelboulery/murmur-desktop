import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Check } from "lucide-react";
import { BarreTitre } from "@/app/BarreTitre";
import { cx } from "@/ui";

export interface EtapesAccueil {
  /** Zero-based rank of the screen among `noms`. */
  index: number;
  noms: string[];
}

const Puce = ({
  n,
  nom,
  etat,
}: {
  n: number;
  nom: string;
  etat: "faite" | "courante" | "avenir";
}) => (
  <span className="flex items-center gap-demi">
    <span
      aria-hidden="true"
      className={cx(
        "grid size-5 place-items-center rounded-full text-mention font-semibold",
        etat === "courante"
          ? "bg-accent-plein text-blanc"
          : "bg-surface-selection text-encre-second",
      )}
    >
      {etat === "faite" ? <Check size={11} strokeWidth={2.5} /> : n}
    </span>
    <span
      className={cx(
        "text-corps",
        etat === "courante"
          ? "font-medium text-encre-titre"
          : "text-encre-second",
      )}
    >
      {nom}
    </span>
  </span>
);

/**
 * Frame of every first-launch screen, as the Mac's welcome window: the steps
 * on top, a title, the screen, then a footer of buttons.
 */
export const Accueil = ({
  etapes,
  titre,
  texte,
  children,
  pied,
  indication,
}: {
  etapes?: EtapesAccueil;
  titre: string;
  texte?: string;
  children: ReactNode;
  /** The buttons, the filled one last. */
  pied: ReactNode;
  /** Short line on the left of the buttons. */
  indication?: ReactNode;
}) => {
  const { t } = useTranslation("reglages");
  return (
    <div
      data-accueil=""
      className="relative isolate flex h-screen cursor-default select-none items-center justify-center overflow-y-auto bg-fond-obsidienne text-corps text-encre-corps"
    >
      <BarreTitre />
      <main className="flex w-[520px] max-w-full flex-col gap-large p-page pt-chapitre">
        {etapes && (
          <ol
            aria-label={t("accueil.etapeSur", {
              n: etapes.index + 1,
              total: etapes.noms.length,
              nom: etapes.noms[etapes.index],
            })}
            className="flex items-center gap-petit"
          >
            {etapes.noms.map((nom, i) => (
              <li key={nom} className="flex items-center gap-petit">
                {i > 0 && (
                  <span
                    aria-hidden="true"
                    className="h-px w-7 bg-arete-filet"
                  />
                )}
                <Puce
                  n={i + 1}
                  nom={nom}
                  etat={
                    i < etapes.index
                      ? "faite"
                      : i === etapes.index
                        ? "courante"
                        : "avenir"
                  }
                />
              </li>
            ))}
          </ol>
        )}
        <header className="flex flex-col gap-serre">
          <h1 className="text-titre-section text-encre-titre">{titre}</h1>
          {texte && <p className="text-corps text-encre-second">{texte}</p>}
        </header>
        {children}
        <footer className="flex items-center gap-petit">
          <div className="min-w-0 flex-1 text-corps text-encre-second">
            {indication}
          </div>
          {pied}
        </footer>
      </main>
    </div>
  );
};
