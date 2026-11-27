import { useState } from "react";
import { useTranslation } from "react-i18next";
import { commands } from "@/bindings";
import { useNavigation } from "@/app/navigation";
import { Bandeau, Bouton, ChampTexte, Groupe, Roue } from "@/ui";
import { appeler } from "./appel";
import { libelleErreur } from "./erreurs";

/** A free question on this meeting (`ask_meeting`), answered by the text model. */
export const QuestionReunion = ({ id }: { id: string }) => {
  const { t } = useTranslation("reunions");
  const aller = useNavigation((s) => s.aller);
  const [question, setQuestion] = useState("");
  const [posee, setPosee] = useState("");
  const [reponse, setReponse] = useState<string | null>(null);
  const [erreur, setErreur] = useState<{
    texte: string;
    sansModele: boolean;
  }>();
  const [enCours, setEnCours] = useState(false);
  const vide = question.trim() === "";

  const demander = async () => {
    if (vide || enCours) return;
    const q = question.trim();
    setEnCours(true);
    setErreur(undefined);
    const r = await appeler(commands.askMeeting(id, q));
    setEnCours(false);
    if (r.ok) {
      setReponse(r.data);
      setPosee(q);
    } else {
      setReponse(null);
      setErreur({
        texte: libelleErreur(t, r),
        sansModele: r.code === "no_text_model",
      });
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
          aria-label={t("fiche.question.libelle")}
          placeholder={t("fiche.question.invite")}
          value={question}
          onChange={(e) => setQuestion(e.target.value)}
        />
        <Bouton type="submit" disabled={vide || enCours}>
          {t("fiche.question.demander")}
        </Bouton>
      </form>
      {enCours && (
        <div className="text-second text-encre-second">
          <Roue libelle={t("fiche.question.enCours")} />
        </div>
      )}
      {erreur && (
        <Bandeau
          message={erreur.texte}
          actions={
            erreur.sansModele ? (
              <Bouton onClick={() => aller("modeles")}>
                {t("fiche.ouvrirModeles")}
              </Bouton>
            ) : undefined
          }
        />
      )}
      {reponse !== null && (
        <Groupe titre={posee}>
          <p className="select-text whitespace-pre-wrap px-large py-moyen text-corps text-encre-corps">
            {reponse}
          </p>
          <div className="px-large py-moyen">
            <Bouton onClick={() => setReponse(null)}>
              {t("fiche.question.effacer")}
            </Bouton>
          </div>
        </Groupe>
      )}
    </div>
  );
};
