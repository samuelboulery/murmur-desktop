import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import { ErrorBoundary } from "@/components/ErrorBoundary";
import { FileDropOverlay } from "@/components/FileDropOverlay";
import SecureInputWarning from "@/components/SecureInputWarning";
import { Bandeau } from "@/ui";
import { BarreLaterale } from "./BarreLaterale";
import { BarreTitre } from "./BarreTitre";
import { Ecran, type OutilsDebug } from "./ecrans";
import { useNavigation } from "./navigation";

/**
 * FondOrganique: opaque background, then a cold blue halo that falls from the
 * top right and drifts slowly. An ellipse of 57% by 48% of the window, centred
 * at 72% of the width, a tenth of the height above the top edge.
 */
const Fond = () => (
  <div
    aria-hidden="true"
    data-coquille="fond"
    className="pointer-events-none absolute inset-0 overflow-hidden bg-fond-obsidienne"
  >
    <div className="absolute -top-[58%] left-[15%] h-[96%] w-[114%] animate-derive bg-[radial-gradient(closest-side,var(--color-halo-voile),transparent)]" />
  </div>
);

/** The main window: title strip, sidebar, and the screen of the section. */
export const Shell = ({ outils }: { outils: OutilsDebug }) => {
  const { t } = useTranslation("commun");
  const rubrique = useNavigation((s) => s.rubrique);
  const aller = useNavigation((s) => s.aller);
  const montrerDictees = useCallback(() => aller("dictees"), [aller]);

  return (
    <div className="relative isolate flex h-screen cursor-default select-none overflow-hidden text-corps text-encre-corps">
      <Fond />
      <BarreTitre />
      <div className="relative flex min-w-0 flex-1">
        <BarreLaterale />
        <main className="flex min-w-0 flex-1 flex-col pt-titre">
          <SecureInputWarning />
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
              <Ecran rubrique={rubrique} outils={outils} />
            </ErrorBoundary>
          </div>
        </main>
      </div>
      <FileDropOverlay onDropped={montrerDictees} />
    </div>
  );
};
