import { useTranslation } from "react-i18next";
import { Check } from "lucide-react";
import { Bouton, Groupe, Rangee, Roue } from "@/ui";
import { RaccourciDictee } from "@/ecrans/reglages/controles";
import { keycapLabel } from "@/lib/utils/keyboard";
import { useOsType } from "@/hooks/useOsType";
import { useSettings } from "@/hooks/useSettings";
import { Accueil, type EtapesAccueil } from "../Accueil";

/** Last screen: the dictation shortcut, shown and changeable, and where the model stands. */
export const Raccourci = ({
  etapes,
  modelePret,
  onBack,
  onFinish,
}: {
  etapes?: EtapesAccueil;
  modelePret: boolean;
  onBack: () => void;
  onFinish: () => void;
}) => {
  const { t } = useTranslation("reglages");
  const os = useOsType();
  const { settings } = useSettings();
  const activation = settings?.shortcut_activation ?? "push_to_talk";
  const touche = settings?.bindings?.transcribe?.current_binding;
  return (
    <Accueil
      etapes={etapes}
      titre={t("accueil.raccourci.titre")}
      texte={t("accueil.raccourci.texte", {
        geste: t(`accueil.raccourci.geste.${activation}`, {
          touche: touche ? keycapLabel(touche, os) : "…",
        }),
      })}
      indication={
        modelePret ? (
          <span className="flex items-center gap-demi">
            <Check size={14} aria-hidden="true" />
            {t("accueil.raccourci.modeleOk")}
          </span>
        ) : (
          <span className="flex items-center gap-petit">
            <Roue libelle={t("accueil.raccourci.modeleAttente")} />
            {t("accueil.raccourci.modeleAttente")}
          </span>
        )
      }
      pied={
        <>
          <Bouton onClick={onBack}>{t("accueil.retour")}</Bouton>
          <Bouton variante="plein" onClick={onFinish}>
            {t("accueil.ouvrir")}
          </Bouton>
        </>
      }
    >
      <Groupe>
        <Rangee libelle={t("raccourcis.dicter")}>
          <RaccourciDictee titre={t("raccourcis.dicter")} />
        </Rangee>
      </Groupe>
    </Accueil>
  );
};
