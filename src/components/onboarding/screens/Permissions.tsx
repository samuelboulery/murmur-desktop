import { useTranslation } from "react-i18next";
import { Check, Circle } from "lucide-react";
import { Bouton, Groupe, Roue } from "@/ui";
import { Accueil, type EtapesAccueil } from "../Accueil";
import type { Permissions as PermissionsState } from "../usePermissions";

const Ligne = ({
  titre,
  detail,
  statut,
  onDemander,
  ouvrir,
  actif,
}: {
  titre: string;
  detail: string;
  statut: PermissionsState["microphone"];
  onDemander: () => void;
  ouvrir: string;
  /** Its turn: permissions are asked one after the other. */
  actif: boolean;
}) => {
  const { t } = useTranslation("reglages");
  return (
    <div className="flex items-center gap-moyen px-large py-moyen">
      <span aria-hidden="true" className="text-encre-second">
        {statut === "granted" ? <Check size={16} /> : <Circle size={16} />}
      </span>
      <span className="flex min-w-0 flex-1 flex-col gap-fin">
        <span className="text-corps text-encre-titre">{titre}</span>
        <span className="text-second text-encre-second">{detail}</span>
      </span>
      {statut === "granted" ? (
        <span className="text-corps text-encre-second">
          {t("accueil.permissions.accordee")}
        </span>
      ) : statut === "waiting" ? (
        <span className="flex items-center gap-petit text-second text-encre-second">
          <Roue libelle={t("accueil.permissions.attente")} />
          {t("accueil.permissions.attente")}
        </span>
      ) : (
        <Bouton disabled={!actif} onClick={onDemander}>
          {ouvrir}
        </Bouton>
      )}
    </div>
  );
};

/** Microphone (Windows, macOS), plus Accessibility on macOS: allowed in order. */
export const Permissions = ({
  permissions,
  etapes,
  onBack,
  onContinue,
}: {
  permissions: PermissionsState;
  etapes?: EtapesAccueil;
  onBack?: () => void;
  onContinue: () => void;
}) => {
  const { t } = useTranslation("reglages");
  const mac = permissions.platform === "macos";
  const suivante = (["microphone", "accessibility"] as const).find(
    (p) => (mac || p === "microphone") && permissions[p] !== "granted",
  );
  return (
    <Accueil
      etapes={etapes}
      titre={t("accueil.permissions.titre")}
      texte={t("accueil.permissions.texte")}
      indication={
        permissions.allGranted ? undefined : t("accueil.permissions.bilan")
      }
      pied={
        <>
          {onBack && <Bouton onClick={onBack}>{t("accueil.retour")}</Bouton>}
          <Bouton
            variante="plein"
            disabled={!permissions.allGranted}
            onClick={onContinue}
          >
            {t("accueil.permissions.continuer")}
          </Bouton>
        </>
      }
    >
      <Groupe>
        <Ligne
          titre={t("accueil.permissions.micro")}
          detail={t("accueil.permissions.microAide")}
          statut={permissions.microphone}
          actif={suivante === "microphone"}
          ouvrir={t("accueil.permissions.ouvrir")}
          onDemander={() => void permissions.requestMicrophone()}
        />
        {mac && (
          <Ligne
            titre={t("accueil.permissions.accessibilite")}
            detail={t("accueil.permissions.accessibiliteAide")}
            statut={permissions.accessibility}
            actif={suivante === "accessibility"}
            ouvrir={t("accueil.permissions.ouvrir")}
            onDemander={() => void permissions.requestAccessibility()}
          />
        )}
      </Groupe>
    </Accueil>
  );
};
