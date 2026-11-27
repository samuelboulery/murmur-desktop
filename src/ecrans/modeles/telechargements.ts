import { useEffect, useState } from "react";
import { events, type DownloadStatus, type ModelFamily } from "@/bindings";

/** Where each model of a family stands, by id, from `ModelDownload`. */
export type Telechargements = Record<string, DownloadStatus>;

/**
 * Follows the downloads of one family. `fini` is called when one ends (done,
 * cancelled, failed) so the list can be read again.
 */
export const useTelechargements = (famille: ModelFamily, fini: () => void) => {
  const [etats, setEtats] = useState<Telechargements>({});

  useEffect(() => {
    let actif = true;
    const ecoute = events.modelDownload.listen((e) => {
      if (!actif || e.payload.family !== famille) return;
      const { model_id: id, status } = e.payload;
      setEtats((avant) => {
        if (status.state === "downloading" || status.state === "verifying")
          return { ...avant, [id]: status };
        // An ended one stays only to say it failed.
        const { [id]: _termine, ...reste } = avant;
        return status.state === "failed" ? { ...reste, [id]: status } : reste;
      });
      if (status.state !== "downloading" && status.state !== "verifying")
        fini();
    });
    ecoute.catch((err) =>
      console.error("model-download listener failed:", err),
    );
    return () => {
      actif = false;
      void ecoute.then((off) => off()).catch(() => undefined);
    };
  }, [famille, fini]);

  const demarre = (id: string) =>
    setEtats((avant) => ({
      ...avant,
      [id]: { state: "downloading", downloaded_bytes: 0, total_bytes: 0 },
    }));
  const oublie = (id: string) =>
    setEtats((avant) => {
      const { [id]: _o, ...reste } = avant;
      return reste;
    });

  return { etats, demarre, oublie };
};
