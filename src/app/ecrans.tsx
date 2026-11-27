import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import {
  AboutSettings,
  AdvancedSettings,
  DebugSettings,
  GeneralSettings,
  HistorySettings,
  MeetingsSettings,
  ModelsSettings,
  PostProcessingSettings,
} from "@/components/settings";
import type { OnboardingStep } from "@/components/onboarding/onboardingStore";
import { useSettings } from "@/hooks/useSettings";
import { EtatVide, Icone, Onglets, Page } from "@/ui";
import { SYMBOLES_RUBRIQUES, useNavigation, type Rubrique } from "./navigation";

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

type SectionReglages =
  "general" | "advanced" | "postprocessing" | "about" | "debug";

const Reglages = ({ outils }: { outils: OutilsDebug }) => {
  const { t } = useTranslation("commun");
  const { settings } = useSettings();
  const element = useNavigation((s) => s.element);
  const ouvrir = useNavigation((s) => s.ouvrir);
  const sections: SectionReglages[] = [
    "general",
    "advanced",
    ...(settings?.post_process_enabled ? (["postprocessing"] as const) : []),
    "about",
    ...(settings?.debug_mode ? (["debug"] as const) : []),
  ];
  const section = sections.find((s) => s === element) ?? "general";
  return (
    <Page
      titre={t("rubriques.reglages.titre")}
      sousTitre={t("rubriques.reglages.sousTitre")}
    >
      <Onglets
        aria-label={t("rubriques.reglages.titre")}
        options={sections.map((s) => ({
          valeur: s,
          libelle: t(`sectionsReglages.${s}`),
        }))}
        valeur={section}
        onChange={ouvrir}
      />
      {section === "general" && <GeneralSettings />}
      {section === "advanced" && <AdvancedSettings />}
      {section === "postprocessing" && <PostProcessingSettings />}
      {section === "about" && <AboutSettings />}
      {section === "debug" && <DebugSettings {...outils} />}
    </Page>
  );
};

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
  reglages: (outils) => <Reglages outils={outils} />,
  modeles: () => <Modeles />,
};

const Modeles = () => {
  const aller = useNavigation((s) => s.aller);
  // The models table scrolls by itself: the page does not.
  return (
    <Existant rubrique="modeles" fixe>
      <ModelsSettings onChangeLanguages={() => aller("reglages", "general")} />
    </Existant>
  );
};

export const Ecran = ({
  rubrique,
  outils,
}: {
  rubrique: Rubrique;
  outils: OutilsDebug;
}) => ECRANS[rubrique](outils);
