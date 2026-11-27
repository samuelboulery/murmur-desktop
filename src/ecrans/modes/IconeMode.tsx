import { Icone } from "@/ui";
import { cx } from "@/ui";
import { symboleDe, teinteDe, type Teinte } from "./logique";

// Written out in full: Tailwind finds a class by reading it.
const FONDS: Record<Teinte, string> = {
  gray: "bg-teinte-gray",
  blue: "bg-teinte-blue",
  indigo: "bg-teinte-indigo",
  orange: "bg-teinte-orange",
  green: "bg-teinte-green",
  purple: "bg-teinte-purple",
  teal: "bg-teinte-teal",
};

/** A mode's square icon: its tint, its drawn symbol in white (IconeCarree on the Mac). */
export const IconeMode = ({
  icone,
  teinte,
  cote = 24,
}: {
  icone: string;
  teinte: string;
  cote?: number;
}) => (
  <span
    aria-hidden="true"
    style={{ width: cote, height: cote }}
    className={cx(
      "grid shrink-0 place-items-center rounded-icone text-blanc",
      FONDS[teinteDe(teinte)],
    )}
  >
    <Icone symbole={symboleDe(icone)} cote={Math.round(cote * 0.68)} />
  </span>
);
