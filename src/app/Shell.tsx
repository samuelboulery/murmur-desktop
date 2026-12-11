import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { events, type MainScreen } from "@/bindings";
import { ErrorBoundary } from "@/components/ErrorBoundary";
import { FileDropOverlay } from "@/components/FileDropOverlay";
import SecureInputWarning from "@/components/SecureInputWarning";
import { Bandeau } from "@/ui";
import { AppelPropose } from "./AppelPropose";
import { BarreLaterale } from "./BarreLaterale";
import { BarreTitre } from "./BarreTitre";
import { Ecran } from "./ecrans";
import { useNavigation, type Rubrique } from "./navigation";

/** The section each screen of the contract names. */
const RUBRIQUE_DE: Record<MainScreen, Rubrique> = {
  dictations: "dictees",
  modes: "modes",
  transcriptions: "transcriptions",
  meetings: "reunions",
  models: "modeles",
  settings: "reglages",
};

/**
 * FondOrganique: opaque background, then a cold blue halo that falls from the
 * top right and drifts slowly. An ellipse of 57% by 48% of the window, centred
 * at 72% of the width, a tenth of the height above the top edge.
 */
export const Fond = () => (
  <div
    aria-hidden="true"
    data-coquille="fond"
    className="pointer-events-none absolute inset-0 overflow-hidden bg-fond-obsidienne"
  >
    <div className="absolute -top-[58%] left-[15%] h-[96%] w-[114%] animate-derive bg-[radial-gradient(closest-side,var(--color-halo-voile),transparent)]" />
  </div>
);

/** The main window: title strip, sidebar, and the screen of the section. */
export const Shell = () => {
  const { t } = useTranslation("commun");
  const rubrique = useNavigation((s) => s.rubrique);
  const aller = useNavigation((s) => s.aller);

  // The tray panel and the pastille open this window on a screen, and
  // sometimes on one project of it.
  useEffect(() => {
    const ecoute = events.navigateTo.listen(({ payload: { route } }) =>
      aller(RUBRIQUE_DE[route.screen], route.project_id),
    );
    return () => {
      void ecoute.then((f) => f());
    };
  }, [aller]);

  return (
    <div className="relative isolate flex h-screen cursor-default select-none overflow-hidden text-corps text-encre-corps">
      <Fond />
      <BarreTitre />
      <div className="relative flex min-w-0 flex-1">
        <BarreLaterale />
        <main className="flex min-w-0 flex-1 flex-col pt-titre">
          <SecureInputWarning />
          <AppelPropose />
          {/* The screen fades in from 6px lower; the one it replaces leaves at once. */}
          <div key={rubrique} className="min-h-0 flex-1 animate-ecran">
            <ErrorBoundary
              context={rubrique}
              fallback={
                <div className="px-page pt-chapitre">
                  <Bandeau message={t("ecran.erreur")} />
                </div>
              }
            >
              <Ecran rubrique={rubrique} />
            </ErrorBoundary>
          </div>
        </main>
      </div>
      <FileDropOverlay />
    </div>
  );
};
