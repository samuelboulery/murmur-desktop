import { CircleX, Search } from "lucide-react";
import { useTranslation } from "react-i18next";

export interface ChampRechercheProps {
  valeur: string;
  onChange: (valeur: string) => void;
  /** Placeholder, also the accessible name. Defaults to "Rechercher". */
  invite?: string;
  /** Width in px. */
  largeur?: number;
}

/** Search field of a screen. It sits in the page, never in the title bar. */
export const ChampRecherche = ({
  valeur,
  onChange,
  invite,
  largeur = 260,
}: ChampRechercheProps) => {
  const { t } = useTranslation("commun");
  const nom = invite ?? t("recherche.invite");
  return (
    <div
      style={{ width: largeur }}
      className="mouvement-doux flex h-controle shrink-0 items-center gap-petit rounded-controle border border-arete-filet bg-surface-repos pl-petit transition-colors focus-within:border-surface-contour focus-within:bg-surface-survol"
    >
      <Search
        size={12}
        aria-hidden="true"
        className="shrink-0 text-encre-faible"
      />
      <input
        type="search"
        value={valeur}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape" && valeur) {
            e.stopPropagation();
            onChange("");
          }
        }}
        placeholder={nom}
        aria-label={nom}
        className="h-full min-w-0 flex-1 bg-transparent text-second text-encre-titre outline-none placeholder:text-encre-faible [&::-webkit-search-cancel-button]:hidden"
      />
      {valeur ? (
        <button
          type="button"
          onClick={() => onChange("")}
          aria-label={t("recherche.effacer")}
          className="focus-contour grid size-6 shrink-0 cursor-pointer place-items-center rounded-controle text-encre-faible hover:text-encre-titre"
        >
          <CircleX size={12} aria-hidden="true" />
        </button>
      ) : (
        <span className="w-petit" />
      )}
    </div>
  );
};
