import { useTranslation } from "react-i18next";
import type { FileJob } from "@/bindings";
import { BarreDouce, Bouton, Groupe, Icone, Roue } from "@/ui";

/**
 * The queue (Mac: libelleAttente and the progress of EtatFichier): one row
 * per request, its progress, cancel while it waits or runs, remove and open
 * once it is over.
 */
export const FileEnCours = ({
  jobs,
  surAnnuler,
  surRetirer,
  surOuvrir,
}: {
  jobs: FileJob[];
  surAnnuler: (id: string) => void;
  surRetirer: (id: string) => void;
  surOuvrir: (projet: string, job: string) => void;
}) => {
  const { t } = useTranslation("transcriptions");
  if (jobs.length === 0) return null;
  return (
    <Groupe titre={t("file.titre", { count: jobs.length })}>
      {jobs.map((job) => {
        const nom =
          job.names.length > 1
            ? t("file.pistes", {
                count: job.names.length,
                noms: job.names.join(", "),
              })
            : (job.names[0] ?? "");
        const e = job.state;
        const enCours = e.state === "waiting" || e.state === "transcribing";
        return (
          <div
            key={job.id}
            className="flex items-center gap-moyen px-large py-moyen"
          >
            <div className="flex min-w-0 flex-1 flex-col gap-serre">
              {e.state === "transcribing" ? (
                <BarreDouce
                  libelle={t("file.transcription", { nom })}
                  valeur={e.percent / 100}
                  detail={`${e.percent} %`}
                />
              ) : (
                <>
                  <span className="truncate text-corps text-encre-corps">
                    {nom}
                  </span>
                  <span
                    role={e.state === "failed" ? "alert" : undefined}
                    className="flex items-center gap-petit text-second text-encre-second"
                  >
                    {e.state === "waiting" && (
                      <Roue cote={12} libelle={t("file.attente")} />
                    )}
                    {e.state === "failed" && (
                      <Icone symbole="exclamationmark.triangle" cote={12} />
                    )}
                    {e.state === "waiting" && t("file.attente")}
                    {e.state === "done" && t("file.fini")}
                    {e.state === "cancelled" && t("file.annulee")}
                    {e.state === "failed" &&
                      t("file.echec", { message: e.message })}
                  </span>
                </>
              )}
            </div>
            {e.state === "done" && (
              <Bouton onClick={() => surOuvrir(e.project_id, job.id)}>
                {t("file.ouvrir")}
              </Bouton>
            )}
            {enCours ? (
              <Bouton onClick={() => surAnnuler(job.id)}>{t("annuler")}</Bouton>
            ) : (
              <Bouton onClick={() => surRetirer(job.id)}>
                {t("file.retirer")}
              </Bouton>
            )}
          </div>
        );
      })}
    </Groupe>
  );
};
