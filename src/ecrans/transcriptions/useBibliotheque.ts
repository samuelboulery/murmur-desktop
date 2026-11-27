import { useCallback, useEffect, useRef, useState } from "react";
import {
  commands,
  events,
  type LibraryItem,
  type LibraryQuery,
} from "@/bindings";
import { appeler } from "./appel";

/**
 * The library for a query, read again when `MeetingsState.revision` moves
 * (every library write grows it) and when a file job finishes. A failure is a
 * message, never a silent empty list.
 */
export const useBibliotheque = (requete: LibraryQuery) => {
  const [liste, setListe] = useState<LibraryItem[] | null>(null);
  const [tags, setTags] = useState<string[]>([]);
  const [erreur, setErreur] = useState<string | null>(null);
  const generation = useRef(0);
  const requeteRef = useRef(requete);
  requeteRef.current = requete;

  const recharger = useCallback(async () => {
    const g = ++generation.current;
    const [l, t] = await Promise.all([
      appeler(commands.listLibrary(requeteRef.current)),
      appeler(commands.listLibraryTags()),
    ]);
    if (g !== generation.current) return;
    if (l.ok) {
      setListe(l.data);
      setErreur(null);
    } else setErreur(l.message);
    if (t.ok) setTags(t.data);
    else setErreur((e) => e ?? t.message);
  }, []);

  const cle = JSON.stringify(requete);
  useEffect(() => {
    void recharger();
  }, [cle, recharger]);

  useEffect(() => {
    let revision: number | null = null;
    let termines = -1;
    const a = events.meetingsState.listen(({ payload }) => {
      if (revision !== null && payload.revision !== revision) void recharger();
      revision = payload.revision;
    });
    const b = events.fileJobsChanged.listen(({ payload }) => {
      const n = payload.jobs.filter((j) => j.state.state === "done").length;
      if (termines >= 0 && n !== termines) void recharger();
      termines = n;
    });
    return () => {
      void a.then((f) => f());
      void b.then((f) => f());
    };
  }, [recharger]);

  return { liste, tags, erreur, setErreur, recharger };
};
