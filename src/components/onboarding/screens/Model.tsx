import { useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Bouton, BarreDouce, Groupe, Roue } from "@/ui";
import type { ModelRow } from "@/lib/models/catalog";
import { formatModelSize } from "@/lib/utils/format";
import { useModelStore } from "@/stores/modelStore";
import { Accueil, type EtapesAccueil } from "../Accueil";
import { useDownloadWords } from "../DownloadStatus";
import type { useOnboardingModels } from "../useOnboardingModels";

type Models = ReturnType<typeof useOnboardingModels>;

const VISIBLES = 3;

const Modele = ({
  row,
  models,
  choisi,
  onChoose,
}: {
  row: ModelRow;
  models: Models;
  choisi: boolean;
  onChoose: (id: string) => void;
}) => {
  const { t } = useTranslation("reglages");
  const mots = useDownloadWords();
  const info = models.infoFor(row.model);
  const etat = models.downloadState(row.model);
  const taille = formatModelSize(info?.size_mb);
  if (!info) return null;

  let action: ReactNode;
  let bas: ReactNode;
  if (etat.state === "downloading") {
    const { done, total } = mots.sizes(etat, info.size_mb);
    action = (
      <Bouton
        onClick={() => void useModelStore.getState().cancelDownload(info.id)}
      >
        {t("accueil.modele.annuler")}
      </Bouton>
    );
    bas = (
      <BarreDouce
        libelle={t("accueil.modele.telechargement", { nom: row.model.name })}
        valeur={etat.total > 0 ? etat.progress : undefined}
        detail={etat.total > 0 ? `${done} / ${total}` : undefined}
      />
    );
  } else if (etat.state === "checking") {
    action = (
      <span className="flex items-center gap-petit text-second text-encre-second">
        <Roue libelle={t("accueil.modele.verification")} />
        {t("accueil.modele.verification")}
      </span>
    );
  } else if (etat.state === "ready") {
    action = (
      <span className="text-corps text-encre-second">
        {t("accueil.modele.pret")}
      </span>
    );
  } else {
    action = (
      <Bouton onClick={() => onChoose(row.model.id)}>
        {etat.state === "failed"
          ? t("accueil.modele.reessayer")
          : t("accueil.modele.telecharger", { taille })}
      </Bouton>
    );
  }

  return (
    <div
      aria-current={choisi ? "true" : undefined}
      className="flex flex-col gap-petit px-large py-moyen"
    >
      <div className="flex items-center justify-between gap-moyen">
        <span className="flex min-w-0 flex-col gap-fin">
          <span className="text-corps text-encre-titre">
            {row.model.name}
            {row.role && (
              <span className="ml-petit text-second text-encre-second">
                {t(`accueil.modele.roles.${row.role}`)}
              </span>
            )}
          </span>
          {row.model.description && (
            <span className="text-second text-encre-second">
              {row.model.description}
            </span>
          )}
          {etat.state === "failed" && (
            <span role="alert" className="text-second text-encre-titre">
              {t("accueil.modele.echec", { nom: row.model.name })}
            </span>
          )}
        </span>
        <span className="flex shrink-0 items-center gap-petit">{action}</span>
      </div>
      {bas}
    </div>
  );
};

/**
 * Choice of the transcription model, for the first launch and for a retired
 * model's replacement. Choosing a model starts its download.
 */
export const Model = ({
  models,
  choisi,
  etapes,
  onBack,
  onChoose,
  onContinue,
  titre,
  texte,
}: {
  models: Models;
  /** Catalog id of the model picked, whatever its download state. */
  choisi: string | null;
  etapes?: EtapesAccueil;
  onBack?: () => void;
  onChoose: (id: string) => void;
  /** Without it the screen has no Continue (a replacement continues by itself). */
  onContinue?: () => void;
  titre?: string;
  texte?: string;
}) => {
  const { t } = useTranslation("reglages");
  const [tous, setTous] = useState(false);
  const { picks, others, partial } = models.groups;
  const reste = [...others, ...partial];
  const montres = [...picks, ...(tous ? reste : [])];
  return (
    <Accueil
      etapes={etapes}
      titre={titre ?? t("accueil.modele.titre")}
      texte={texte ?? t("accueil.modele.texte")}
      pied={
        <>
          {onBack && <Bouton onClick={onBack}>{t("accueil.retour")}</Bouton>}
          {onContinue && (
            <Bouton variante="plein" disabled={!choisi} onClick={onContinue}>
              {t("accueil.permissions.continuer")}
            </Bouton>
          )}
        </>
      }
    >
      {montres.length === 0 ? (
        <p className="text-corps text-encre-second">
          {t("accueil.modele.aucun")}
        </p>
      ) : (
        <Groupe>
          {montres.map((row) => (
            <Modele
              key={row.model.id}
              row={row}
              models={models}
              choisi={choisi === row.model.id}
              onChoose={onChoose}
            />
          ))}
          {reste.length > 0 && (
            <div className="px-large py-moyen">
              <Bouton variante="fantome" onClick={() => setTous((v) => !v)}>
                {tous
                  ? t("accueil.modele.moins")
                  : t("accueil.modele.plus", { count: reste.length })}
              </Bouton>
            </div>
          )}
        </Groupe>
      )}
    </Accueil>
  );
};
