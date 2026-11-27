import {
  forwardRef,
  type InputHTMLAttributes,
  type TextareaHTMLAttributes,
} from "react";
import { cx } from "./cx";

const SURFACE =
  "focus-contour mouvement-doux rounded-controle border bg-surface-repos px-[10px] text-corps text-encre-corps transition-colors placeholder:text-encre-faible disabled:opacity-42";

export interface ChampTexteProps extends InputHTMLAttributes<HTMLInputElement> {
  /** Refused entry: the edge turns to full ink. Say why next to the field. */
  invalide?: boolean;
}

/** Single-line field on the control surface. Give it a width (`className="w-[220px]"`). */
export const ChampTexte = forwardRef<HTMLInputElement, ChampTexteProps>(
  ({ invalide = false, className, type = "text", ...rest }, ref) => (
    <input
      ref={ref}
      type={type}
      aria-invalid={invalide || undefined}
      className={cx(
        SURFACE,
        "h-controle",
        invalide ? "border-encre-titre" : "border-arete-controle",
        className,
      )}
      {...rest}
    />
  ),
);
ChampTexte.displayName = "ChampTexte";

export interface ZoneTexteProps extends TextareaHTMLAttributes<HTMLTextAreaElement> {
  invalide?: boolean;
}

/** The same field over several lines. */
export const ZoneTexte = forwardRef<HTMLTextAreaElement, ZoneTexteProps>(
  ({ invalide = false, className, rows = 4, ...rest }, ref) => (
    <textarea
      ref={ref}
      rows={rows}
      aria-invalid={invalide || undefined}
      className={cx(
        SURFACE,
        "w-full resize-y py-demi",
        invalide ? "border-encre-titre" : "border-arete-controle",
        className,
      )}
      {...rest}
    />
  ),
);
ZoneTexte.displayName = "ZoneTexte";
