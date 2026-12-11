import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { commands, events, type PastilleShape } from "@/bindings";
import { phraseErreur } from "@/lib/erreurs";
import { Bandeau, Bouton } from "@/ui";

type Reponse = Parameters<typeof commands.answerMeetingProposal>[0];

/**
 * The pastille's two questions, asked again in the main window: record the
 * call that was detected, and go on when the recorded app let go of the
 * microphone. The pastille never takes the focus, so that it does not steal
 * it from the call; without this strip those answers could only be given
 * with a mouse.
 */
export const AppelPropose = () => {
  const { t } = useTranslation("fenetres");
  const [forme, setForme] = useState<PastilleShape | null>(null);
  const [echec, setEchec] = useState<string | null>(null);

  useEffect(() => {
    let vivant = true;
    void commands
      .getPastilleState()
      .then((r) => {
        if (vivant && r.status === "ok") setForme(r.data.shape);
      })
      .catch((e: unknown) => console.error("get_pastille_state threw:", e));
    const ecoute = events.pastilleState.listen(({ payload }) => {
      setForme((avant) => {
        if (avant?.shape !== payload.shape.shape) setEchec(null);
        return payload.shape;
      });
    });
    return () => {
      vivant = false;
      void ecoute.then((f) => f());
    };
  }, []);

  const faire = async (
    nom: string,
    appel: Promise<{ status: "ok" } | { status: "error"; error: unknown }>,
  ) => {
    try {
      const r = await appel;
      if (r.status === "error") {
        console.error(`${nom} failed:`, r.error);
        setEchec(phraseErreur(r.error, "fenetres"));
      }
    } catch (e) {
      console.error(`${nom} threw:`, e);
      setEchec(phraseErreur(e));
    }
  };
  const repondre = (reponse: Reponse) =>
    void faire(
      "answer_meeting_proposal",
      commands.answerMeetingProposal(reponse),
    );

  if (forme?.shape !== "proposed" && forme?.shape !== "ending") return null;
  return (
    <div data-coquille="appel" className="flex flex-col gap-petit px-page">
      {forme.shape === "proposed" ? (
        <Bandeau
          message={t("pastille.utiliseLeMicro", { nom: forme.app.name })}
          actions={
            <>
              <Bouton onClick={() => repondre("record")}>
                {t("pastille.enregistrer")}
              </Bouton>
              <Bouton
                title={t("pastille.toujoursAide")}
                onClick={() => repondre("always_for_app")}
              >
                {t("pastille.toujours")}
              </Bouton>
              <Bouton
                title={t("pastille.jamaisAide")}
                onClick={() => repondre("never_for_app")}
              >
                {t("pastille.jamais")}
              </Bouton>
              <Bouton onClick={() => repondre("ignore")}>
                {t("pastille.ignorer")}
              </Bouton>
            </>
          }
        />
      ) : (
        <Bandeau
          // Not the countdown: an alert that changes every second is read
          // aloud every second.
          message={t("pastille.aLacheLeMicro", { nom: forme.app_name })}
          actions={
            <Bouton
              onClick={() =>
                void faire(
                  "continue_meeting_recording",
                  commands.continueMeetingRecording(),
                )
              }
            >
              {t("pastille.continuer")}
            </Bouton>
          }
        />
      )}
      {echec && <Bandeau message={echec} />}
    </div>
  );
};
