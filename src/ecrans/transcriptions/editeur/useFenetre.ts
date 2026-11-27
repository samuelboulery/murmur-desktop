import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { decalageDe, fenetre } from "../logique";

/** Rows of unknown height: this is what stands for them until measured. */
const ESTIMATION = 56;
const MARGE = 400;

/**
 * Renders only the rows near the viewport of a scrolling list (thousands of
 * segments stay fluid). Rows are measured once drawn: mark each with
 * `data-rang`. No dependency.
 */
export const useFenetre = (n: number) => {
  const defilant = useRef<HTMLDivElement>(null);
  const hauteurs = useRef(new Map<number, number>());
  const [haut, setHaut] = useState(0);
  const [vue, setVue] = useState(700);
  const [, setVersion] = useState(0);

  useEffect(() => {
    const el = defilant.current;
    if (!el) return;
    const mesurer = () => setVue(el.clientHeight);
    mesurer();
    // A narrower list wraps more: what was measured no longer holds.
    const obs = new ResizeObserver(() => {
      hauteurs.current.clear();
      mesurer();
    });
    obs.observe(el);
    return () => obs.disconnect();
  }, []);

  const f = fenetre(hauteurs.current, n, ESTIMATION, haut, vue, MARGE);

  // Measure the rows drawn; a change redraws once with the true spacers.
  useLayoutEffect(() => {
    const el = defilant.current;
    if (!el) return;
    let change = false;
    for (const ligne of el.querySelectorAll<HTMLElement>("[data-rang]")) {
      const rang = Number(ligne.dataset.rang);
      const h = ligne.getBoundingClientRect().height;
      if (h > 0 && hauteurs.current.get(rang) !== h) {
        hauteurs.current.set(rang, h);
        change = true;
      }
    }
    if (change) setVersion((v) => v + 1);
  });

  const surDefilement = useCallback(
    () => setHaut(defilant.current?.scrollTop ?? 0),
    [],
  );

  /** Scrolls so that row `rang` sits in the middle. */
  const montrer = useCallback((rang: number) => {
    const el = defilant.current;
    if (!el) return;
    const h = hauteurs.current.get(rang) ?? ESTIMATION;
    el.scrollTop = Math.max(
      0,
      decalageDe(hauteurs.current, rang, ESTIMATION) -
        el.clientHeight / 2 +
        h / 2,
    );
  }, []);

  return { defilant, fenetre: f, surDefilement, montrer };
};
