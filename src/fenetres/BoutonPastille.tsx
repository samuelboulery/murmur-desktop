import type { ReactNode } from "react";
import { cx, Icone, type Symbole } from "@/ui";

export interface BoutonPastilleProps {
  /** A drawn glyph alone (the title is then its accessible name), or the title as text. */
  symbole?: Symbole;
  titre: string;
  /** Tooltip; the title by default. */
  aide?: string;
  principal?: boolean;
  disabled?: boolean;
  onClick: () => void;
  children?: ReactNode;
}

/**
 * Button of the pastille and the carnet: 28 by 26 for a glyph, the title
 * otherwise; the filled blue one is the proposal's (Pastille.swift, BoutonPastille).
 */
export const BoutonPastille = ({
  symbole,
  titre,
  aide,
  principal = false,
  disabled = false,
  onClick,
}: BoutonPastilleProps) => (
  <button
    type="button"
    aria-label={titre}
    title={aide ?? titre}
    disabled={disabled}
    onClick={onClick}
    data-principal={principal || undefined}
    className={cx(
      "focus-contour mouvement-doux flex h-[26px] shrink-0 cursor-pointer items-center justify-center rounded-controle transition-[filter,scale] hover:brightness-125 active:scale-97 disabled:cursor-default disabled:text-encre-eteinte disabled:hover:brightness-100",
      symbole ? "w-controle" : "px-[10px] text-mention font-medium",
      principal
        ? "bg-accent-plein text-blanc"
        : "bg-surface-repos text-encre-corps",
    )}
  >
    {symbole ? <Icone symbole={symbole} cote={14} /> : titre}
  </button>
);
