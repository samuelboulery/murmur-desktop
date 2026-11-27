import { useEffect, useRef, type ReactNode } from "react";

/**
 * A sheet over the window, on the native `<dialog>`: focus is trapped and
 * Escape closes. Mounted only while open. The Mac's detail of a dictation is
 * one; `Dialogue` (one question, one filled button) does not fit it.
 */
export const Feuille = ({
  idTitre,
  onFermer,
  children,
}: {
  /** Id of the heading inside `children`, the sheet's accessible name. */
  idTitre: string;
  onFermer: () => void;
  children: ReactNode;
}) => {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialogue = ref.current;
    if (dialogue && !dialogue.open) dialogue.showModal();
    return () => dialogue?.close();
  }, []);
  return (
    <dialog
      ref={ref}
      aria-labelledby={idTitre}
      onCancel={(e) => {
        e.preventDefault();
        onFermer();
      }}
      className="surface-taillee m-auto w-[min(460px,calc(100vw-var(--spacing-chapitre)))] rounded-carte p-page text-encre-corps shadow-flottant backdrop:bg-voile open:animate-flottant"
    >
      {children}
    </dialog>
  );
};
