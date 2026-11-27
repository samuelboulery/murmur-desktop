import type { ReactNode } from "react";
import { cx } from "./cx";
import { EntetePage, type EntetePageProps } from "./EntetePage";

export interface PageProps extends EntetePageProps {
  children: ReactNode;
  /** Fixed strip under the scrolling content. */
  pied?: ReactNode;
  /**
   * The content fills the height left and does not scroll as a whole: for a
   * screen whose own list or table scrolls.
   */
  fixe?: boolean;
}

/**
 * A screen: header, then scrolling content at the same gutter, bounded to the
 * reading width (720px) unless `large`.
 */
export const Page = ({
  children,
  pied,
  fixe = false,
  large = false,
  ...entete
}: PageProps) => (
  <div className="flex h-full min-h-0 flex-col">
    <EntetePage large={large} {...entete} />
    <div
      className={cx(
        "min-h-0 flex-1",
        fixe ? "flex flex-col" : "overflow-y-auto",
      )}
    >
      <div
        className={cx(
          "flex flex-col gap-large px-page pb-page",
          fixe && "min-h-0 flex-1",
          !large &&
            "max-w-[calc(var(--spacing-colonne)+2*var(--spacing-page))]",
        )}
      >
        {children}
      </div>
    </div>
    {pied}
  </div>
);
