import { forwardRef, type ButtonHTMLAttributes, type ReactNode } from "react";
import { cx } from "./cx";

/**
 * `doux` is the default carved button, `plein` the single blue action of a
 * page header, `fantome` a bare text button, `icone` a square with a glyph
 * (give it an `aria-label`).
 */
export type VarianteBouton = "doux" | "plein" | "fantome" | "icone";

export interface BoutonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variante?: VarianteBouton;
  /** Glyph set before the text, or alone with `variante="icone"`. */
  icone?: ReactNode;
}

const BASE =
  "focus-contour mouvement-doux inline-flex h-controle shrink-0 cursor-pointer select-none items-center justify-center gap-demi whitespace-nowrap rounded-controle text-second transition-[background-color,border-color,color,opacity,scale] active:scale-97 active:opacity-78 disabled:pointer-events-none disabled:opacity-42";

const VARIANTES: Record<VarianteBouton, string> = {
  doux: "border border-arete-controle bg-surface-bouton px-moyen text-encre-corps hover:border-arete-survol hover:bg-surface-selection hover:text-encre-titre",
  plein:
    "border border-transparent bg-accent-plein px-moyen font-medium text-blanc hover:bg-accent-plein-survol",
  fantome:
    "border border-transparent px-serre text-encre-second hover:text-encre-titre",
  icone:
    "w-controle border border-arete-controle bg-surface-bouton text-encre-second hover:border-arete-survol hover:bg-surface-selection hover:text-encre-titre",
};

/** Button of the art direction. Never the system chrome. */
export const Bouton = forwardRef<HTMLButtonElement, BoutonProps>(
  (
    { variante = "doux", icone, children, className, type = "button", ...rest },
    ref,
  ) => (
    <button
      ref={ref}
      type={type}
      data-variante={variante}
      className={cx(BASE, VARIANTES[variante], className)}
      {...rest}
    >
      {icone}
      {variante !== "icone" && children}
    </button>
  ),
);
Bouton.displayName = "Bouton";
