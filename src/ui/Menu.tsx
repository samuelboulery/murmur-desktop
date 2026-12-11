import {
  useId,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { usePressAway } from "@/hooks/usePressAway";
import { cx } from "./cx";
import { Icone } from "./icones/Icone";

export interface ElementMenu {
  libelle: string;
  action: () => void;
  icone?: ReactNode;
  desactive?: boolean;
}

export interface MenuProps {
  /** Text of the button, and its accessible name when `icone` is set. */
  titre: string;
  /** Glyph alone, without a chevron: the "more" button of a row. */
  icone?: ReactNode;
  elements: ElementMenu[];
  /** Side of the button the list is aligned on. */
  alignement?: "gauche" | "droite";
}

/** Where the list opens, and how tall it may be before it scrolls. */
interface Pose {
  versLeHaut: boolean;
  hauteur: number;
}

/** The corner the list grows from: the one that touches its button. */
const ORIGINES = {
  bas: { gauche: "origin-top-left", droite: "origin-top-right" },
  haut: { gauche: "origin-bottom-left", droite: "origin-bottom-right" },
} as const;

/** Room kept between the list and the edge that would cut it. */
const MARGE = 8;
/** Height of one entry, for the estimate made before the list exists. */
const HAUTEUR_ENTREE = 30;

/**
 * The list opens under its button, or above when the room under it is too
 * short for its entries and there is more above. The edge is the window's,
 * or that of the nearest ancestor that clips (a sheet, a scrolling column):
 * past it the entries could not be reached.
 */
const poser = (bouton: HTMLElement, entrees: number): Pose => {
  const r = bouton.getBoundingClientRect();
  let haut = 0;
  let bas = window.innerHeight;
  for (let e = bouton.parentElement; e; e = e.parentElement) {
    if (getComputedStyle(e).overflowY !== "visible") {
      const cadre = e.getBoundingClientRect();
      haut = Math.max(haut, cadre.top);
      bas = Math.min(bas, cadre.bottom);
    }
  }
  const dessous = bas - r.bottom - MARGE;
  const dessus = r.top - haut - MARGE;
  const besoin = entrees * HAUTEUR_ENTREE + MARGE;
  const versLeHaut = dessous < besoin && dessus > dessous;
  return {
    versLeHaut,
    hauteur: Math.max(versLeHaut ? dessus : dessous, HAUTEUR_ENTREE * 2),
  };
};

/** Menu of actions: the surface of a picker and a chevron saying it opens. */
export const Menu = ({
  titre,
  icone,
  elements,
  alignement = "gauche",
}: MenuProps) => {
  const [ouvert, setOuvert] = useState(false);
  const [pose, setPose] = useState<Pose>({ versLeHaut: false, hauteur: 0 });
  const racine = useRef<HTMLDivElement>(null);
  const bouton = useRef<HTMLButtonElement>(null);
  const id = useId();
  usePressAway(ouvert, racine, () => setOuvert(false));

  const entrees = () =>
    Array.from(
      racine.current?.querySelectorAll<HTMLElement>(
        '[role="menuitem"]:not(:disabled)',
      ) ?? [],
    );
  const ouvrir = (dernier = false) => {
    if (bouton.current) setPose(poser(bouton.current, elements.length));
    setOuvert(true);
    requestAnimationFrame(() => {
      const liste = entrees();
      liste[dernier ? liste.length - 1 : 0]?.focus();
    });
  };
  const fermer = () => {
    setOuvert(false);
    bouton.current?.focus();
  };
  const naviguer = (e: KeyboardEvent) => {
    const liste = entrees();
    const index = liste.indexOf(document.activeElement as HTMLElement);
    const cibles: Record<string, number> = {
      ArrowDown: index + 1,
      ArrowUp: index - 1,
      Home: 0,
      End: liste.length - 1,
    };
    if (e.key === "Escape") {
      e.stopPropagation();
      fermer();
    } else if (e.key === "Tab") {
      setOuvert(false);
    } else if (e.key in cibles) {
      e.preventDefault();
      liste[(cibles[e.key] + liste.length) % liste.length]?.focus();
    }
  };

  return (
    <div ref={racine} className="relative inline-flex shrink-0">
      <button
        ref={bouton}
        type="button"
        aria-haspopup="menu"
        aria-expanded={ouvert}
        aria-controls={ouvert ? id : undefined}
        aria-label={icone ? titre : undefined}
        onClick={() => (ouvert ? setOuvert(false) : ouvrir())}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            e.preventDefault();
            ouvrir(e.key === "ArrowUp");
          }
        }}
        className={cx(
          "focus-contour mouvement-doux inline-flex h-controle cursor-pointer items-center whitespace-nowrap rounded-controle border border-arete-controle bg-surface-repos text-second transition-colors hover:border-arete-survol hover:bg-surface-survol",
          icone
            ? "w-controle justify-center text-encre-second"
            : "gap-petit pr-petit pl-moyen text-encre-corps",
        )}
      >
        {icone ?? (
          <>
            {titre}
            <Icone
              symbole="chevron.down"
              cote={12}
              className="text-encre-second"
            />
          </>
        )}
      </button>
      {ouvert && (
        <div
          id={id}
          role="menu"
          aria-label={titre}
          onKeyDown={naviguer}
          className={cx(
            "surface-taillee absolute z-40 flex min-w-[180px] animate-flottant flex-col overflow-y-auto rounded-ligne p-serre shadow-flottant",
            pose.versLeHaut
              ? "bottom-[calc(100%+var(--spacing-serre))]"
              : "top-[calc(100%+var(--spacing-serre))]",
            alignement === "droite" ? "right-0" : "left-0",
            ORIGINES[pose.versLeHaut ? "haut" : "bas"][alignement],
          )}
          style={{ maxHeight: pose.hauteur }}
        >
          {elements.map((element) => (
            <button
              key={element.libelle}
              type="button"
              role="menuitem"
              disabled={element.desactive}
              onClick={() => {
                fermer();
                element.action();
              }}
              className="flex h-controle cursor-pointer items-center gap-petit whitespace-nowrap rounded-controle px-petit text-left text-corps text-encre-corps focus-contour shrink-0 hover:bg-surface-survol hover:text-encre-titre focus-visible:bg-surface-survol focus-visible:text-encre-titre disabled:pointer-events-none disabled:opacity-42"
            >
              {element.icone}
              {element.libelle}
            </button>
          ))}
        </div>
      )}
    </div>
  );
};
