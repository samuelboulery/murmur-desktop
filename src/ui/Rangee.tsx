import type { ReactNode } from "react";
import { cx } from "./cx";

export interface RangeeProps {
  libelle: string;
  /** One sentence under the label. */
  aide?: string;
  /** The control, set on the right. Without one the row is plain text. */
  children?: ReactNode;
  /** Dims the label with its control. Disable the control itself too. */
  desactive?: boolean;
  /**
   * Stacks free content under the label instead of a control on the right
   * (a list, a progress bar, several buttons).
   */
  libre?: boolean;
}

/**
 * Row of a `Groupe`: label on the left, control on the right, one gutter for
 * all. A label with help text keeps at least `libelle` of width: below it the
 * control moves under the text, still on the right, instead of squeezing it
 * into a column of single words. It is a `<label>`, so its single control takes the label as its name;
 * with `libre` it is a plain block.
 */
export const Rangee = ({
  libelle,
  aide,
  children,
  desactive = false,
  libre = false,
}: RangeeProps) => {
  const texte = (
    <span
      className={cx(
        "flex min-w-0 flex-col gap-fin",
        !libre && "flex-1",
        !libre && aide && "basis-libelle",
        desactive && "opacity-42",
      )}
    >
      <span className="text-corps text-encre-corps">{libelle}</span>
      {aide && <span className="text-corps text-encre-second">{aide}</span>}
    </span>
  );
  if (libre) {
    return (
      <div className="flex flex-col gap-petit px-large py-moyen">
        {texte}
        {children}
      </div>
    );
  }
  return (
    <label className="flex flex-wrap items-center justify-between gap-x-moyen gap-y-petit px-large py-moyen">
      {texte}
      {children && (
        <span className="ml-auto flex shrink-0 items-center gap-petit">
          {children}
        </span>
      )}
    </label>
  );
};
