import { useEffect, useId, useRef, type ReactNode } from "react";
import { Bouton } from "./Bouton";

export interface DialogueProps {
  ouvert: boolean;
  titre: string;
  /** One sentence saying what will happen. */
  texte?: string;
  /** Free content between the text and the buttons. */
  children?: ReactNode;
  /** The action, on the filled button. */
  confirmer: { libelle: string; action: () => void; desactive?: boolean };
  /** Label of the button that closes without acting. */
  annuler: string;
  /** Called when it closes any other way than confirming: button, Escape. */
  onFermer: () => void;
}

/** Confirmation, on the native `<dialog>`: focus is trapped, Escape closes. */
export const Dialogue = ({
  ouvert,
  titre,
  texte,
  children,
  confirmer,
  annuler,
  onFermer,
}: DialogueProps) => {
  const ref = useRef<HTMLDialogElement>(null);
  const idTitre = useId();
  const idTexte = useId();

  useEffect(() => {
    const dialogue = ref.current;
    if (!dialogue) return;
    if (ouvert && !dialogue.open) dialogue.showModal();
    if (!ouvert && dialogue.open) dialogue.close();
  }, [ouvert]);

  return (
    <dialog
      ref={ref}
      aria-labelledby={idTitre}
      aria-describedby={texte ? idTexte : undefined}
      onCancel={(e) => {
        e.preventDefault();
        onFermer();
      }}
      className="surface-taillee m-auto w-[min(420px,calc(100vw-var(--spacing-chapitre)))] rounded-carte p-page text-encre-corps shadow-flottant backdrop:bg-voile open:animate-flottant"
    >
      <div className="flex flex-col gap-petit">
        <h2 id={idTitre} className="text-titre-section text-encre-titre">
          {titre}
        </h2>
        {texte && (
          <p id={idTexte} className="text-corps text-encre-second">
            {texte}
          </p>
        )}
        {children}
        <div className="flex justify-end gap-petit pt-moyen">
          <Bouton onClick={onFermer}>{annuler}</Bouton>
          <Bouton
            variante="plein"
            disabled={confirmer.desactive}
            onClick={confirmer.action}
          >
            {confirmer.libelle}
          </Bouton>
        </div>
      </div>
    </dialog>
  );
};
