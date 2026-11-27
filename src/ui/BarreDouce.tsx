import type { ReactNode } from "react";
import { Roue } from "./Roue";

export interface BarreDouceProps {
  /** Done fraction, 0 to 1. Without it: the wheel and the label. */
  valeur?: number;
  libelle: string;
  /** Text under the bar: "12 Mo sur 40", "3 min". */
  detail?: ReactNode;
}

/** Progress of a job: a 4px accent bar. */
export const BarreDouce = ({ valeur, libelle, detail }: BarreDouceProps) => {
  if (valeur === undefined) {
    return (
      <div className="flex items-center gap-petit text-second text-encre-corps">
        <Roue libelle={libelle} />
        <span aria-hidden="true">{libelle}</span>
      </div>
    );
  }
  const fraction = Math.min(Math.max(valeur, 0), 1);
  return (
    <div className="flex w-full flex-col gap-serre">
      <span className="text-second text-encre-corps">{libelle}</span>
      <div
        role="progressbar"
        aria-label={libelle}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(fraction * 100)}
        className="h-1 w-full overflow-hidden rounded-full bg-surface-selection"
      >
        <div
          style={{ width: `${fraction * 100}%` }}
          className="h-full rounded-full bg-accent-obsidienne transition-[width] duration-200 ease-linear"
        />
      </div>
      {detail && (
        <span className="text-mention tabular-nums text-encre-second">
          {detail}
        </span>
      )}
    </div>
  );
};
