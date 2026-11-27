import type { ReactNode } from "react";
import { Icone } from "./icones/Icone";

export interface BandeauProps {
  /** The fact. A failed command is shown here, never swallowed. */
  message: string;
  /** Replaces the warning triangle. */
  icone?: ReactNode;
  /** The button that settles it. */
  actions?: ReactNode;
}

/**
 * Alert strip at the top of a page. Never a color alone: the art direction
 * has no red, the glyph and the contrast carry the alert.
 */
export const Bandeau = ({ message, icone, actions }: BandeauProps) => (
  <div
    role="alert"
    className="flex items-center gap-petit rounded-controle border border-arete-bandeau bg-surface-repos px-moyen py-petit text-encre-titre"
  >
    {icone ?? <Icone symbole="exclamationmark.triangle" cote={14} />}
    <p className="min-w-0 flex-1 select-text text-second">{message}</p>
    {actions && (
      <div className="flex shrink-0 items-center gap-petit">{actions}</div>
    )}
  </div>
);
