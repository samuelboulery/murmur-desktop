import type { ReactNode } from "react";
import { cx } from "./cx";

export interface CarteProps {
  children: ReactNode;
  /** Inner margin. `false` for content that goes edge to edge. */
  marge?: boolean;
  className?: string;
}

/** Carved surface with the large radius; content is left aligned. */
export const Carte = ({ children, marge = true, className }: CarteProps) => (
  <div
    className={cx(
      "surface-taillee w-full rounded-carte",
      marge && "p-large",
      className,
    )}
  >
    {children}
  </div>
);
