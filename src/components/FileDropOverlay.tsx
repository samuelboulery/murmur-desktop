import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useNavigation } from "@/app/navigation";
import { mettreEnFile } from "@/ecrans/transcriptions/fichiers";
import { Bandeau, Bouton, Dialogue, Icone } from "@/ui";

interface FileDropOverlayProps {
  /** Kept for the shell, which still passes it: the overlay now goes to Transcriptions itself. */
  onDropped?: () => void;
}

type Choix = "projets" | "pistes";

/**
 * Files dropped anywhere on the window join the transcription queue (Mac:
 * `dropDestination` of VueFichiers). Several files ask the Mac's question:
 * one project per file, or the tracks of one project. A refusal (no model,
 * a file that is not audio) is shown at once.
 */
export const FileDropOverlay = (_props: FileDropOverlayProps) => {
  const { t } = useTranslation("transcriptions");
  const aller = useNavigation((s) => s.aller);
  const [survol, setSurvol] = useState(false);
  const [attente, setAttente] = useState<string[] | null>(null);
  const [choix, setChoix] = useState<Choix>("projets");
  const [erreur, setErreur] = useState<string | null>(null);

  const lancer = async (chemins: string[], pistes: boolean) => {
    const echec = await mettreEnFile(chemins, pistes);
    setErreur(echec);
    aller("transcriptions");
  };

  useEffect(() => {
    const ecoute = getCurrentWebview().onDragDropEvent((event) => {
      const { payload } = event;
      if (payload.type === "enter") setSurvol(payload.paths.length > 0);
      else if (payload.type === "leave") setSurvol(false);
      else if (payload.type === "drop") {
        setSurvol(false);
        if (payload.paths.length === 0) return;
        if (payload.paths.length === 1) void lancer(payload.paths, false);
        else {
          setChoix("projets");
          setAttente(payload.paths);
        }
      }
    });
    return () => {
      void ecoute.then((f) => f());
    };
  }, []);

  return (
    <>
      {survol && (
        <div className="pointer-events-none fixed inset-0 z-50 bg-fond-obsidienne/85 p-moyen">
          <div className="flex size-full flex-col items-center justify-center gap-petit rounded-carte border-2 border-dashed border-accent-obsidienne text-center">
            <Icone
              symbole="waveform"
              cote={44}
              className="text-accent-obsidienne"
            />
            <p className="text-titre-section text-encre-titre">
              {t("depot.titre")}
            </p>
            <p className="text-corps text-encre-second">{t("depot.texte")}</p>
          </div>
        </div>
      )}
      {erreur && (
        <div className="fixed inset-x-page top-titre z-50 mt-petit">
          <Bandeau
            message={erreur}
            actions={
              <Bouton onClick={() => setErreur(null)}>{t("fermer")}</Bouton>
            }
          />
        </div>
      )}
      <Dialogue
        ouvert={attente !== null}
        titre={t("depot.plusieurs", { count: attente?.length ?? 0 })}
        annuler={t("annuler")}
        onFermer={() => setAttente(null)}
        confirmer={{
          libelle: t("depot.transcrire"),
          action: () => {
            const chemins = attente;
            setAttente(null);
            if (chemins) void lancer(chemins, choix === "pistes");
          },
        }}
      >
        <fieldset className="flex flex-col gap-petit pt-petit">
          <legend className="sr-only">{t("depot.question")}</legend>
          {(["projets", "pistes"] as const).map((c) => (
            <label
              key={c}
              className="flex cursor-pointer items-start gap-petit text-corps text-encre-corps"
            >
              <input
                type="radio"
                name="depot"
                checked={choix === c}
                onChange={() => setChoix(c)}
                className="mt-[3px] accent-accent-obsidienne"
              />
              <span className="flex flex-col">
                {t(`depot.${c}`)}
                <span className="text-second text-encre-second">
                  {t(`depot.${c}Aide`)}
                </span>
              </span>
            </label>
          ))}
        </fieldset>
      </Dialogue>
    </>
  );
};
