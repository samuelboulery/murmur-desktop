import { useEffect, useRef, useState } from "react";
import { commands, events, type MeetingsState } from "@/bindings";
import { lire } from "./appel";

/**
 * The meetings in motion (recording, jobs, library revision) as Rust says
 * them: the whole state at each event, never patched by hand.
 */
export const useEtatReunions = () => {
  const [etat, setEtat] = useState<MeetingsState | null>(null);
  const [erreur, setErreur] = useState<string | null>(null);
  const recu = useRef(false);

  useEffect(() => {
    let vivant = true;
    void lire(commands.getMeetingsState()).then((r) => {
      if (!vivant || recu.current) return;
      if (r.ok) setEtat(r.data);
      else setErreur(r.message);
    });
    const ecoute = events.meetingsState.listen(({ payload }) => {
      recu.current = true;
      setEtat(payload);
      setErreur(null);
    });
    return () => {
      vivant = false;
      void ecoute.then((retirer) => retirer());
    };
  }, []);

  return { etat, erreur };
};
