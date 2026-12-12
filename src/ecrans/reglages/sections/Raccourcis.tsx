import { useTranslation } from "react-i18next";
import { useSettings } from "@/hooks/useSettings";
import { useOsType } from "@/hooks/useOsType";
import { Groupe, Rangee, Selecteur } from "@/ui";
import { RaccourciDictee, RaccourciKlythi } from "../controles";
import { useKlythi } from "../useKlythi";
import { Erreur } from "../BandeauErreur";

/** The Mac's "Raccourcis" section: keyboard. Links (klythi://) are the Mac's only. */
export const Raccourcis = () => {
  const { t } = useTranslation("reglages");
  const os = useOsType();
  const { settings, updateSetting } = useSettings();
  const { reglages, erreur, modifier } = useKlythi();
  if (!settings || !reglages) return <Erreur erreur={erreur} />;
  const mac = os === "macos";
  return (
    <>
      <Erreur erreur={erreur} />
      <Groupe titre={t("raccourcis.titre")} note={t("raccourcis.note")}>
        <Rangee
          libelle={t("raccourcis.dicter")}
          aide={t("raccourcis.dicterAide")}
        >
          <RaccourciDictee titre={t("raccourcis.dicter")} />
        </Rangee>
        <Rangee
          libelle={t("raccourcis.declenchement")}
          aide={t("raccourcis.declenchementAide")}
        >
          <Selecteur
            largeur={300}
            valeur={settings.shortcut_activation ?? "push_to_talk"}
            onChange={(v) => void updateSetting("shortcut_activation", v)}
            options={(
              ["push_to_talk", "toggle", "hold_or_toggle"] as const
            ).map((v) => ({ valeur: v, libelle: t(`raccourcis.modes.${v}`) }))}
          />
        </Rangee>
        <Rangee
          libelle={t("raccourcis.suivant")}
          aide={t("raccourcis.suivantAide")}
        >
          <RaccourciKlythi
            titre={t("raccourcis.suivant")}
            valeur={reglages.dictation.next_mode_shortcut}
            onChange={(v) =>
              void modifier((s) => {
                s.dictation.next_mode_shortcut = v;
              })
            }
          />
        </Rangee>
        <Rangee
          libelle={t("raccourcis.repere")}
          aide={t("raccourcis.repereAide")}
        >
          <RaccourciKlythi
            titre={t("raccourcis.repere")}
            valeur={reglages.meeting.marker_shortcut}
            defaut={mac ? "option+m" : "alt+m"}
            onChange={(v) =>
              void modifier((s) => {
                s.meeting.marker_shortcut = v;
              })
            }
          />
        </Rangee>
        <Rangee
          libelle={t("raccourcis.carnet")}
          aide={t("raccourcis.carnetAide")}
        >
          <RaccourciKlythi
            titre={t("raccourcis.carnet")}
            valeur={reglages.meeting.notebook_shortcut}
            defaut={mac ? "option+n" : "alt+n"}
            onChange={(v) =>
              void modifier((s) => {
                s.meeting.notebook_shortcut = v;
              })
            }
          />
        </Rangee>
      </Groupe>
    </>
  );
};
