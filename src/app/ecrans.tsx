import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { HistorySettings, MeetingsSettings } from "@/components/settings";
import { EcranModeles } from "@/ecrans/modeles";
import { EcranReglages } from "@/ecrans/reglages";
import type { OnboardingStep } from "@/components/onboarding/onboardingStore";
import { EtatVide, Icone, Page } from "@/ui";
import { SYMBOLES_RUBRIQUES, type Rubrique } from "./navigation";

/** What the Debug page needs from the app: replaying onboarding and migration. */
export interface OutilsDebug {
  onPreviewOnboarding: (step: OnboardingStep) => void;
  onRunOnboarding: () => void;
  onRunModelMigration: () => void;
}

// Each section still shows Handy's screen, kept whole inside a `Page`. A
// rewritten screen lives under src/ecrans/<rubrique>/ and replaces its entry
// in ECRANS below; when the last one is replaced this file only maps
// sections to screens.

const AVenir = ({ rubrique }: { rubrique: Rubrique }) => {
  const { t } = useTranslation("commun");
  return (
    <Page
      titre={t(`rubriques.${rubrique}.titre`)}
      sousTitre={t(`rubriques.${rubrique}.sousTitre`)}
      fixe
    >
      <EtatVide
        titre={t("aVenir.titre")}
        texte={t("aVenir.texte")}
        icone={<Icone symbole={SYMBOLES_RUBRIQUES[rubrique]} cote={28} />}
      />
    </Page>
  );
};

const Existant = ({
  rubrique,
  fixe,
  children,
}: {
  rubrique: Rubrique;
  fixe?: boolean;
  children: ReactNode;
}) => {
  const { t } = useTranslation("commun");
  return (
    <Page
      titre={t(`rubriques.${rubrique}.titre`)}
      sousTitre={t(`rubriques.${rubrique}.sousTitre`)}
      fixe={fixe}
    >
      {children}
    </Page>
  );
};

const ECRANS: Record<Rubrique, (outils: OutilsDebug) => ReactNode> = {
  dictees: () => (
    <Existant rubrique="dictees">
      <HistorySettings />
    </Existant>
  ),
  modes: () => <AVenir rubrique="modes" />,
  transcriptions: () => <AVenir rubrique="transcriptions" />,
  reunions: () => (
    <Existant rubrique="reunions">
      <MeetingsSettings />
    </Existant>
  ),
  reglages: (outils) => <EcranReglages outils={outils} />,
  modeles: () => <EcranModeles />,
};

export const Ecran = ({
  rubrique,
  outils,
}: {
  rubrique: Rubrique;
  outils: OutilsDebug;
}) => ECRANS[rubrique](outils);
