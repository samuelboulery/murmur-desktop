import type { ReactNode } from "react";
import type { OnboardingStep } from "@/components/onboarding/onboardingStore";
import { Dictees } from "@/ecrans/dictees/Dictees";
import { Modes } from "@/ecrans/modes/Modes";
import { Transcriptions } from "@/ecrans/transcriptions/Transcriptions";
import { Reunions } from "@/ecrans/reunions/Reunions";
import { EcranModeles } from "@/ecrans/modeles";
import { EcranReglages } from "@/ecrans/reglages";
import type { Rubrique } from "./navigation";

/** What the Debug page needs from the app: replaying onboarding and migration. */
export interface OutilsDebug {
  onPreviewOnboarding: (step: OnboardingStep) => void;
  onRunOnboarding: () => void;
  onRunModelMigration: () => void;
}

// Maps each section to its screen, under src/ecrans/<rubrique>/.
const ECRANS: Record<Rubrique, (outils: OutilsDebug) => ReactNode> = {
  dictees: () => <Dictees />,
  modes: () => <Modes />,
  transcriptions: () => <Transcriptions />,
  reunions: () => <Reunions />,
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
