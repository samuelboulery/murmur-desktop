import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { ModelInfo } from "@/bindings";
import { useSettings } from "@/hooks/useSettings";
import { downloadStateOf } from "@/lib/models/downloadState";
import { useModelStore } from "@/stores/modelStore";
import { Bandeau, BarreDouce, Bouton, Groupe, Roue } from "@/ui";
import { formatOctets } from "./format";
import { Ligne } from "./Ligne";

const VISIBLES = 4;

/** The speech recognition of macOS: built in, nothing to download or delete. */
const SYSTEME = "apple-speech";

/**
 * A model is recommended only when it understands the language of Réglages
 * (the interface's when that one is "auto"): "fr" matches "fr" and "fr-FR".
 */
const recommande = (info: ModelInfo, langue: string) =>
  info.is_recommended &&
  info.supported_languages.some(
    (l) => l.split("-")[0].toLowerCase() === langue.split("-")[0].toLowerCase(),
  );

const Modele = ({
  info,
  courant,
  conseille,
}: {
  info: ModelInfo;
  courant: boolean;
  conseille: boolean;
}) => {
  const { t, i18n } = useTranslation("modeles");
  const models = useModelStore((s) => s.models);
  const downloadingModels = useModelStore((s) => s.downloadingModels);
  const verifyingModels = useModelStore((s) => s.verifyingModels);
  const downloadProgress = useModelStore((s) => s.downloadProgress);
  const etat = downloadStateOf(
    { models, downloadingModels, verifyingModels, downloadProgress },
    info.id,
  );
  const store = useModelStore.getState;
  const taille = formatOctets(info.size_mb * 1_000_000, i18n.language);
  const systeme = info.id === SYSTEME;
  const detail = [
    courant ? t("transcription.utilise") : null,
    conseille ? t("transcription.recommande") : null,
    systeme ? t("transcription.apple.detail") : taille,
  ]
    .filter(Boolean)
    .join(" · ");

  let actions;
  let bas;
  if (etat.state === "downloading") {
    actions = (
      <Bouton onClick={() => void store().cancelDownload(info.id)}>
        {t("transcription.annuler")}
      </Bouton>
    );
    bas = (
      <BarreDouce
        libelle={t("transcription.telechargement", { nom: info.name })}
        valeur={etat.total > 0 ? etat.progress : undefined}
        detail={
          etat.total > 0
            ? `${formatOctets(etat.downloaded, i18n.language)} / ${formatOctets(etat.total, i18n.language)}`
            : undefined
        }
      />
    );
  } else if (systeme) {
    actions = !courant && (
      <Bouton onClick={() => void store().selectModel(info.id)}>
        {t("transcription.choisir")}
      </Bouton>
    );
  } else if (etat.state === "checking") {
    actions = <Roue libelle={t("transcription.verification")} />;
  } else if (etat.state === "ready") {
    actions = (
      <>
        {!courant && (
          <Bouton onClick={() => void store().selectModel(info.id)}>
            {t("transcription.choisir")}
          </Bouton>
        )}
        <Bouton
          disabled={courant}
          title={courant ? t("transcription.supprimerUtilise") : undefined}
          onClick={() => void store().deleteModel(info.id)}
        >
          {t("transcription.supprimer")}
        </Bouton>
      </>
    );
  } else {
    actions = (
      <Bouton onClick={() => void store().downloadModel(info.id)}>
        {t("transcription.telecharger", { taille })}
      </Bouton>
    );
  }
  return (
    <Ligne
      nom={systeme ? t("transcription.apple.nom") : info.name}
      detail={detail}
      bas={bas}
    >
      {actions}
    </Ligne>
  );
};

/** The speech-to-text models of Handy: download, choose, delete. */
export const Transcription = () => {
  const { t, i18n } = useTranslation("modeles");
  const { settings } = useSettings();
  const choisie = settings?.selected_language;
  const langue = !choisie || choisie === "auto" ? i18n.language : choisie;
  const models = useModelStore((s) => s.models);
  const courant = useModelStore((s) => s.currentModel);
  const erreur = useModelStore((s) => s.error);
  const [tous, setTous] = useState(false);

  const surDisque = models.filter((m) => m.is_downloaded || m.is_downloading);
  const autres = models
    .filter((m) => !m.is_downloaded && !m.is_downloading)
    .sort(
      (a, b) => Number(recommande(b, langue)) - Number(recommande(a, langue)),
    );
  const montres = tous ? autres : autres.slice(0, VISIBLES);

  return (
    <div className="flex flex-col gap-large">
      {erreur && <Bandeau message={erreur} />}
      <Groupe titre={t("transcription.titre")} note={t("transcription.note")}>
        {surDisque.length === 0 && (
          <p className="px-large py-moyen text-corps text-encre-second">
            {t("transcription.aucun")}
          </p>
        )}
        {surDisque.map((m) => (
          <Modele
            key={m.id}
            info={m}
            courant={m.id === courant}
            conseille={recommande(m, langue)}
          />
        ))}
      </Groupe>
      {autres.length > 0 && (
        <Groupe titre={t("transcription.disponibles")}>
          {montres.map((m) => (
            <Modele
              key={m.id}
              info={m}
              courant={false}
              conseille={recommande(m, langue)}
            />
          ))}
          {autres.length > VISIBLES && (
            <div className="px-large py-moyen">
              <Bouton variante="fantome" onClick={() => setTous((v) => !v)}>
                {tous
                  ? t("transcription.moins")
                  : t("transcription.plus", {
                      count: autres.length - VISIBLES,
                    })}
              </Bouton>
            </div>
          )}
        </Groupe>
      )}
    </div>
  );
};
