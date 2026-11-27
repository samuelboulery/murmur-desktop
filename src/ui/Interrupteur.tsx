import type { ButtonHTMLAttributes } from "react";
import { cx } from "./cx";

export interface InterrupteurProps extends Omit<
  ButtonHTMLAttributes<HTMLButtonElement>,
  "onChange" | "role" | "type"
> {
  actif: boolean;
  onChange: (actif: boolean) => void;
}

/**
 * Switch, 34 by 18 with a 24px click zone. Its name comes from the `Rangee`
 * that holds it, or from an `aria-label`.
 */
export const Interrupteur = ({
  actif,
  onChange,
  className,
  ...rest
}: InterrupteurProps) => (
  <button
    type="button"
    role="switch"
    aria-checked={actif}
    onClick={() => onChange(!actif)}
    className={cx(
      "focus-contour group flex h-6 w-[34px] shrink-0 cursor-pointer items-center rounded-full disabled:pointer-events-none disabled:opacity-42",
      className,
    )}
    {...rest}
  >
    <span
      className={cx(
        "mouvement-vif flex h-[18px] w-full items-center rounded-full px-fin transition-colors group-hover:brightness-110",
        actif ? "bg-accent-obsidienne" : "bg-surface-piste",
      )}
    >
      <span
        className={cx(
          "mouvement-vif size-[14px] rounded-full transition-[translate,background-color]",
          actif ? "translate-x-4 bg-blanc" : "bg-pouce-eteint",
        )}
      />
    </span>
  </button>
);
