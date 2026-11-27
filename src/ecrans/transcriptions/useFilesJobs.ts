import { useCallback, useEffect, useState } from "react";
import { commands, events, type FileJob } from "@/bindings";
import { appeler } from "./appel";

/** The file queue: read once, then the whole queue arrives with each event. */
export const useFilesJobs = () => {
  const [jobs, setJobs] = useState<FileJob[]>([]);
  const [erreur, setErreur] = useState<string | null>(null);

  useEffect(() => {
    let vivant = true;
    void appeler(commands.listFileJobs()).then((r) => {
      if (!vivant) return;
      if (r.ok) setJobs(r.data);
      else setErreur(r.message);
    });
    const ecoute = events.fileJobsChanged.listen(({ payload }) =>
      setJobs(payload.jobs),
    );
    return () => {
      vivant = false;
      void ecoute.then((f) => f());
    };
  }, []);

  const agir = useCallback(
    async (commande: ReturnType<typeof commands.cancelFileJob>) => {
      const r = await appeler(commande);
      setErreur(r.ok ? null : r.message);
    },
    [],
  );

  return {
    jobs,
    erreur,
    annuler: (id: string) => agir(commands.cancelFileJob(id)),
    retirer: (id: string) => agir(commands.dismissFileJob(id)),
  };
};
