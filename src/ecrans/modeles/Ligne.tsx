import type { ReactNode } from "react";

/**
 * A row of a model list: name and facts on the left, actions on the right.
 * Not a `Rangee` (a label): it holds several buttons.
 */
export const Ligne = ({
  nom,
  detail,
  children,
  bas,
}: {
  nom: string;
  detail?: string;
  /** The actions. */
  children?: ReactNode;
  /** Full-width content under the row (progress). */
  bas?: ReactNode;
}) => (
  <div className="flex flex-col gap-petit px-large py-moyen">
    <div className="flex items-center justify-between gap-moyen">
      <span className="flex min-w-0 flex-col gap-fin">
        <span className="text-corps text-encre-corps">{nom}</span>
        {detail && (
          <span className="text-corps text-encre-second">{detail}</span>
        )}
      </span>
      {children && (
        <span className="flex shrink-0 items-center gap-petit">{children}</span>
      )}
    </div>
    {bas}
  </div>
);
