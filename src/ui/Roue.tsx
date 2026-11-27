import { useTranslation } from "react-i18next";

export interface RoueProps {
  /** Side in px. */
  cote?: number;
  /** Replaces "En cours" as the accessible name. */
  libelle?: string;
}

/** Waiting, duration unknown: an accent arc that turns, still under reduced motion. */
export const Roue = ({ cote = 14, libelle }: RoueProps) => {
  const { t } = useTranslation("commun");
  return (
    <svg
      role="status"
      aria-label={libelle ?? t("enCours")}
      width={cote}
      height={cote}
      viewBox="0 0 16 16"
      fill="none"
      className="shrink-0 animate-roue stroke-accent-obsidienne"
    >
      <circle
        cx="8"
        cy="8"
        r="7"
        strokeWidth={(2 * 16) / cote}
        strokeLinecap="round"
        pathLength={1}
        strokeDasharray="0.72 1"
      />
    </svg>
  );
};
