import { useCallback, useEffect, useRef, useState } from "react";
import { commands, events } from "@/bindings";
import { appeler } from "./appel";
import { appliquer, type Liste, type Vue } from "./liste";

/** Entries per page: Rust's `DEFAULT_PAGE`, asked for explicitly. */
const PAGE = 50;

/**
 * The history (or its trash) as the interface holds it: first page, more on
 * demand, kept in step with `DictationHistoryChanged`. A failure is a
 * message, never a silent empty list.
 */
export const useListeDictees = (vue: Vue, surEvenement: () => void) => {
  const [liste, setListe] = useState<Liste | null>(null);
  const [erreur, setErreur] = useState<string | null>(null);
  const [plusEnCours, setPlusEnCours] = useState(false);
  const generation = useRef(0);
  const vueRef = useRef(vue);
  vueRef.current = vue;
  const listeRef = useRef(liste);
  listeRef.current = liste;
  const surEvenementRef = useRef(surEvenement);
  surEvenementRef.current = surEvenement;

  const lire = (cursor: number | null) =>
    appeler(
      commands.listDictations({
        search: vueRef.current.search || null,
        trashed: vueRef.current.trashed,
        cursor,
        limit: PAGE,
      }),
    );

  const recharger = useCallback(async () => {
    const g = ++generation.current;
    const r = await lire(null);
    if (g !== generation.current) return;
    if (r.ok) {
      setListe({
        entries: r.data.entries,
        total: r.data.total,
        next: r.data.next_cursor,
      });
      setErreur(null);
    } else setErreur(r.message);
  }, []);

  const precedente = useRef(vue.trashed);
  useEffect(() => {
    if (precedente.current !== vue.trashed) {
      precedente.current = vue.trashed;
      setListe(null);
    }
    void recharger();
  }, [vue.trashed, vue.search, recharger]);

  const plus = async () => {
    const actuelle = listeRef.current;
    if (!actuelle || actuelle.next === null || plusEnCours) return;
    const g = generation.current;
    setPlusEnCours(true);
    const r = await lire(actuelle.next);
    setPlusEnCours(false);
    if (g !== generation.current) return;
    if (!r.ok) return setErreur(r.message);
    setErreur(null);
    setListe((l) => {
      if (!l) return l;
      const connus = new Set(l.entries.map((e) => e.id));
      return {
        entries: [
          ...l.entries,
          ...r.data.entries.filter((e) => !connus.has(e.id)),
        ],
        total: r.data.total,
        next: r.data.next_cursor,
      };
    });
  };

  useEffect(() => {
    const ecoute = events.dictationHistoryChanged.listen(({ payload }) => {
      const actuelle = listeRef.current;
      if (actuelle) {
        const r = appliquer(actuelle, payload, vueRef.current);
        if (r.refetch) void recharger();
        else setListe(r.liste);
      }
      surEvenementRef.current();
    });
    return () => {
      void ecoute.then((retirer) => retirer());
    };
  }, [recharger]);

  return { liste, setListe, erreur, setErreur, plusEnCours, plus, recharger };
};
