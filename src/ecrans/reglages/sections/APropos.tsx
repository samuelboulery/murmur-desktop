import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getVersion } from "@tauri-apps/api/app";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Bandeau, Bouton, Groupe, Rangee } from "@/ui";

const HANDY = "https://github.com/cjpais/Handy";
const LICENCE = "https://github.com/cjpais/Handy/blob/main/LICENSE";

/** Version, credit to Handy, licences. */
export const APropos = () => {
  const { t } = useTranslation("reglages");
  const [version, setVersion] = useState("");
  const [echec, setEchec] = useState<string | null>(null);

  useEffect(() => {
    getVersion()
      .then(setVersion)
      .catch((e) => {
        console.error("get version failed:", e);
        setEchec(t("apropos.versionEchec"));
      });
  }, [t]);

  const ouvrir = (url: string) =>
    openUrl(url).catch((e) => {
      console.error("open url failed:", e);
      setEchec(t("apropos.lienEchec", { url }));
    });

  return (
    <>
      {echec && <Bandeau message={echec} />}
      <Groupe titre={t("apropos.titre")}>
        <Rangee libelle={t("apropos.version")}>
          <span className="text-corps tabular-nums text-encre-second">
            {version}
          </span>
        </Rangee>
        <Rangee libelle={t("apropos.credit")} aide={t("apropos.creditAide")}>
          <Bouton onClick={() => void ouvrir(HANDY)}>
            {t("apropos.projet")}
          </Bouton>
        </Rangee>
        <Rangee
          libelle={t("apropos.licences")}
          aide={t("apropos.licencesAide")}
        >
          <Bouton onClick={() => void ouvrir(LICENCE)}>
            {t("apropos.voir")}
          </Bouton>
        </Rangee>
      </Groupe>
    </>
  );
};
