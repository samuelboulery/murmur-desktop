import { ChevronLeft } from "lucide-react";
import type { ReactNode } from "react";

export interface EntetePageProps {
  titre: string;
  sousTitre?: string;
  /**
   * Controls on the right, their bottom on the subtitle's baseline. At most
   * one `Bouton variante="plein"`: the main action of the page.
   */
  actions?: ReactNode;
  /** Name of the list this screen was opened from, shown above the title. */
  retour?: { libelle: string; action: () => void };
  /** Bounds the header to the page's reading width. */
  large?: boolean;
}

/** Screen header: large title in the content, the window has no title. */
export const EntetePage = ({
  titre,
  sousTitre,
  actions,
  retour,
  large = false,
}: EntetePageProps) => (
  <header data-entete-page className="shrink-0 px-page pt-chapitre pb-page">
    <div
      className={
        large
          ? "relative flex items-end"
          : "relative flex max-w-colonne items-end"
      }
    >
      <div className="flex min-w-0 flex-1 flex-col gap-serre">
        {retour && (
          <button
            type="button"
            onClick={retour.action}
            className="focus-contour absolute -top-6 left-0 flex h-6 cursor-pointer items-center gap-fin rounded-controle text-second text-encre-second hover:text-encre-titre"
          >
            <ChevronLeft size={12} aria-hidden="true" />
            {retour.libelle}
          </button>
        )}
        <h1 className="text-titre-page text-encre-titre">{titre}</h1>
        {sousTitre && (
          <p className="max-w-[600px] text-corps leading-[19px] text-encre-second">
            {sousTitre}
          </p>
        )}
      </div>
      {actions && (
        <div className="ml-moyen flex shrink-0 items-center gap-petit">
          {actions}
        </div>
      )}
    </div>
  </header>
);
