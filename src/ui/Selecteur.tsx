import type { SelectHTMLAttributes } from "react";
import { Icone } from "./icones/Icone";

export interface OptionSelecteur<T extends string> {
  valeur: T;
  libelle: string;
}

export interface SelecteurProps<T extends string> extends Omit<
  SelectHTMLAttributes<HTMLSelectElement>,
  "value" | "onChange" | "children"
> {
  options: OptionSelecteur<T>[];
  valeur: T;
  onChange: (valeur: T) => void;
  /** Width in px: fixed, as on the Mac. */
  largeur?: number;
}

/** Picker: the native menu under the control surface and a chevron. */
export const Selecteur = <T extends string>({
  options,
  valeur,
  onChange,
  largeur = 200,
  ...rest
}: SelecteurProps<T>) => (
  <span style={{ width: largeur }} className="relative inline-flex shrink-0">
    <select
      value={valeur}
      onChange={(e) => onChange(e.target.value as T)}
      className="focus-contour mouvement-doux h-controle w-full cursor-pointer appearance-none truncate rounded-controle border border-arete-controle bg-surface-repos pr-[28px] pl-[10px] text-corps text-encre-corps transition-colors hover:border-arete-survol hover:bg-surface-survol disabled:pointer-events-none disabled:opacity-42"
      {...rest}
    >
      {options.map((option) => (
        <option key={option.valeur} value={option.valeur}>
          {option.libelle}
        </option>
      ))}
    </select>
    <Icone
      symbole="chevron.down"
      cote={12}
      className="pointer-events-none absolute top-1/2 right-petit -translate-y-1/2 text-encre-second"
    />
  </span>
);
