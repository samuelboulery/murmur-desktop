import { useId } from "react";
import { TRACES, type Symbole, type Trace } from "./traces";

export interface IconeProps {
  symbole: Symbole;
  /** Side of the square, in px. */
  cote?: number;
  /** Plays the comet once along the strokes each time it turns true. */
  comete?: boolean;
  className?: string;
}

/**
 * A drawn icon of the macOS app. It takes the text color and is hidden from
 * assistive technology: the control that holds it carries the name.
 */
export const Icone = ({
  symbole,
  cote = 16,
  comete = false,
  className,
}: IconeProps) => {
  const id = useId();
  const trace: Trace = TRACES[symbole];
  return (
    <svg
      width={cote}
      height={cote}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.6}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
      data-icone={symbole}
      className={className ? `shrink-0 ${className}` : "shrink-0"}
    >
      {trace.derriere && (
        <>
          <mask
            id={id}
            maskUnits="userSpaceOnUse"
            x="0"
            y="0"
            width="24"
            height="24"
          >
            <rect width="24" height="24" fill="white" stroke="none" />
            {trace.derriere.masque.map((d) => (
              <path
                key={d}
                d={d}
                fill="black"
                stroke="black"
                strokeWidth={3.4}
              />
            ))}
          </mask>
          <g mask={`url(#${id})`}>
            {trace.derriere.traits.map((d) => (
              <path key={d} d={d} />
            ))}
          </g>
        </>
      )}
      {trace.traits.map((d) => (
        <path key={d} d={d} />
      ))}
      {trace.pleins?.map((d) => (
        <path key={d} d={d} fill="currentColor" stroke="none" />
      ))}
      {comete && (
        <g className="stroke-blanc [filter:drop-shadow(0_0_1.5px_var(--color-eclat-comete))]">
          {trace.traits.map((d) => (
            <path
              key={d}
              d={d}
              pathLength={1}
              strokeDasharray="0.25 1"
              strokeDashoffset={-1}
              className="animate-comete"
            />
          ))}
        </g>
      )}
    </svg>
  );
};
