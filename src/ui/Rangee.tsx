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
 * all. It is a `<label>`, so its single control takes the label as its name;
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
      className={cx("flex min-w-0 flex-col gap-fin", desactive && "opacity-42")}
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
    <label className="flex items-center justify-between gap-moyen px-large py-moyen">
      {texte}
      {children && (
        <span className="flex shrink-0 items-center gap-petit">{children}</span>
      )}
    </label>
  );
};
