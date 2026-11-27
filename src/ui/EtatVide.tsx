import type { ReactNode } from "react";

export interface EtatVideProps {
  titre: string;
  /** Glyph, drawn 28px in faint ink: `<Icone symbole="doc.text" cote={28} />`. */
  icone: ReactNode;
  /** One sentence. */
  texte?: string;
  actions?: ReactNode;
}

/** Empty state, centred in the room it is given. */
export const EtatVide = ({ titre, icone, texte, actions }: EtatVideProps) => (
  <div className="flex size-full min-h-[240px] flex-col items-center justify-center gap-petit p-page text-center">
    <span className="pb-petit text-encre-faible">{icone}</span>
    <h2 className="text-titre-section text-encre-titre">{titre}</h2>
    {texte && (
      <p className="max-w-[360px] text-corps text-encre-second">{texte}</p>
    )}
    {actions && (
      <div className="flex items-center gap-petit pt-petit">{actions}</div>
    )}
  </div>
);
