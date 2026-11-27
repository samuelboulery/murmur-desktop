import { useState } from "react";
import { useTranslation } from "react-i18next";
import { commands, type MeetingsAnswer } from "@/bindings";
import { Bandeau, Bouton, ChampTexte, Groupe, Roue } from "@/ui";
import { appeler } from "./appel";
import { libelleErreur } from "./erreurs";
import { horloge } from "./liste";

/**
 * A question put to every meeting (Mac: `questionATous`): the answer, then
 * the passages it cites, each with its meeting and its time. A click on a
 * passage opens its meeting.
 */
export const QuestionATous = ({
  surOuvrir,
}: {
  surOuvrir: (id: string) => void;
}) => {
  const { t } = useTranslation("reunions");
  const [question, setQuestion] = useState("");
  const [posee, setPosee] = useState("");
  const [enCours, setEnCours] = useState(false);
  const [erreur, setErreur] = useState<string | null>(null);
  const [reponse, setReponse] = useState<MeetingsAnswer | null>(null);
  const vide = question.trim() === "";

  const demander = async () => {
    if (vide || enCours) return;
    const q = question.trim();
    setEnCours(true);
    setErreur(null);
    const r = await appeler(commands.askMeetings(q));
    setEnCours(false);
    if (r.ok) {
      setReponse(r.data);
      setPosee(q);
    } else {
      setReponse(null);
      setErreur(libelleErreur(t, r));
    }
  };

  return (
    <div className="flex flex-col gap-petit">
      <form
        className="flex items-center gap-petit"
        onSubmit={(e) => {
          e.preventDefault();
          void demander();
        }}
      >
        <ChampTexte
          className="min-w-0 flex-1"
          aria-label={t("question.libelle")}
          placeholder={t("question.invite")}
          value={question}
          onChange={(e) => setQuestion(e.target.value)}
        />
        <Bouton
          type="submit"
          disabled={vide || enCours}
          title={t("question.aide")}
        >
          {t("question.demander")}
        </Bouton>
      </form>
      {enCours && (
        <div className="text-second text-encre-second">
          <Roue libelle={t("question.enCours")} />
        </div>
      )}
      {erreur && <Bandeau message={erreur} />}
      {reponse && (
        <Groupe titre={posee}>
          <p className="select-text whitespace-pre-wrap px-large py-moyen text-corps text-encre-corps">
            {reponse.answer}
          </p>
          {reponse.passages.map((p) => (
            <button
              key={p.number}
              type="button"
              title={t("question.ouvrir")}
              onClick={() => surOuvrir(p.meeting_id)}
              className="focus-contour mouvement-doux flex w-full cursor-pointer items-baseline gap-moyen px-large py-petit text-left hover:bg-surface-effleuree"
            >
              <span className="w-[40px] text-second tabular-nums text-encre-faible">
                [{p.number}]
              </span>
              <span className="min-w-0 flex-1 truncate text-corps text-encre-corps">
                {p.title}
              </span>
              <span className="text-corps tabular-nums text-encre-second">
                {p.position_ms === null
                  ? t("question.compteRendu")
                  : horloge(p.position_ms / 1000)}
              </span>
            </button>
          ))}
          <div className="px-large py-moyen">
            <Bouton onClick={() => setReponse(null)}>
              {t("question.effacer")}
            </Bouton>
          </div>
        </Groupe>
      )}
    </div>
  );
};
