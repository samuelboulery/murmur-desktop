import type { ReactNode } from "react";

/** Section caption: spaced capitals in faint ink. A `Groupe` title is one. */
export const Legende = ({
  children,
  id,
}: {
  children: ReactNode;
  id?: string;
}) => (
  <h2 id={id} className="text-legende uppercase text-encre-faible">
    {children}
  </h2>
);
