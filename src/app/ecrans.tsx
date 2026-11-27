import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { MeetingsSettings } from "@/components/settings";
import type { OnboardingStep } from "@/components/onboarding/onboardingStore";
import { Page } from "@/ui";
import { Dictees } from "@/ecrans/dictees/Dictees";
import { Modes } from "@/ecrans/modes/Modes";
import { Transcriptions } from "@/ecrans/transcriptions/Transcriptions";
import { EcranModeles } from "@/ecrans/modeles";
import { EcranReglages } from "@/ecrans/reglages";
import type { Rubrique } from "./navigation";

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
  dictees: () => <Dictees />,
  modes: () => <Modes />,
  transcriptions: () => <Transcriptions />,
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
