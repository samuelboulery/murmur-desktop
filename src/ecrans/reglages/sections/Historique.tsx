import { useState } from "react";
import { useTranslation } from "react-i18next";
import { commands } from "@/bindings";
import { useSettings } from "@/hooks/useSettings";
import { Bandeau, Bouton, Dialogue, Groupe, Interrupteur, Rangee } from "@/ui";
import { ChampNombre, usePlage } from "../controles";
import { Erreur } from "../BandeauErreur";
import { libelleErreur } from "../erreur";
import { useKlythi } from "../useKlythi";

const LIMITE: [number, number] = [10, 1000];
const JOURS: [number, number] = [0, 3650];
const CORBEILLE: [number, number] = [1, 365];

/** The Mac's "Historique" section (without Spotlight, which is the Mac's). */
export const Historique = () => {
  const { t } = useTranslation("reglages");
  const plage = usePlage();
  const { settings, updateSetting } = useSettings();
  const { reglages, erreur, modifier } = useKlythi();
  const [confirmer, setConfirmer] = useState(false);
  const [echec, setEchec] = useState<string | null>(null);
  if (!reglages || !settings) return <Erreur erreur={erreur} />;
  const d = reglages.dictation;

  const vider = async () => {
    setConfirmer(false);
    try {
      const r = await commands.trashAllDictations();
      if (r.status === "error") {
        console.error("trash_all_dictations refused:", r.error);
        setEchec(libelleErreur(t, r.error));
      } else setEchec(null);
    } catch (e) {
      console.error("trash_all_dictations failed:", e);
      setEchec(libelleErreur(t, String(e)));
    }
  };

  return (
    <>
      <Erreur erreur={erreur} />
      {echec && <Bandeau message={echec} />}
      <Groupe titre={t("historique.titre")}>
        <Rangee libelle={t("historique.garder")}>
          <Interrupteur
            actif={d.keep_history}
            onChange={(v) =>
              void modifier((s) => {
                s.dictation.keep_history = v;
              })
            }
          />
        </Rangee>
        <Rangee libelle={t("historique.limite")} aide={plage(...LIMITE)}>
          <ChampNombre
            nom={t("historique.limite")}
            valeur={settings.history_limit ?? 200}
            bornes={LIMITE}
            onChange={(v) => void updateSetting("history_limit", v)}
          />
        </Rangee>
        <Rangee
          libelle={t("historique.duree")}
          aide={`${t("historique.dureeAide")} ${plage(...JOURS, t("nombre.jours"))}`}
        >
          <ChampNombre
            nom={t("historique.duree")}
            valeur={d.history_days}
            bornes={JOURS}
            unite={t("nombre.jours")}
            onChange={(v) =>
              void modifier((s) => {
                s.dictation.history_days = v;
              })
            }
          />
        </Rangee>
        <Rangee
          libelle={t("historique.corbeille")}
          aide={plage(...CORBEILLE, t("nombre.jours"))}
        >
          <ChampNombre
            nom={t("historique.corbeille")}
            valeur={d.trash_days}
            bornes={CORBEILLE}
            unite={t("nombre.jours")}
            onChange={(v) =>
              void modifier((s) => {
                s.dictation.trash_days = v;
              })
            }
          />
        </Rangee>
        <Rangee libelle={t("historique.vider")} libre>
          <div>
            <Bouton onClick={() => setConfirmer(true)}>
              {t("historique.viderBouton")}
            </Bouton>
          </div>
        </Rangee>
      </Groupe>
      <Dialogue
        ouvert={confirmer}
        titre={t("historique.confirmer.titre")}
        texte={t("historique.confirmer.texte", { jours: d.trash_days })}
        confirmer={{
          libelle: t("historique.confirmer.action"),
          action: () => void vider(),
        }}
        annuler={t("historique.confirmer.annuler")}
        onFermer={() => setConfirmer(false)}
      />
    </>
  );
};
