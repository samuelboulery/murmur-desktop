import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useOsType } from "@/hooks/useOsType";
import { useSettings } from "@/hooks/useSettings";
import { keycapLabels } from "@/lib/utils/keyboard";
import { useNoticeStore } from "@/stores/noticeStore";
import { cx, Icone, Touche } from "@/ui";
import {
  RUBRIQUES,
  SYMBOLES_RUBRIQUES,
  useNavigation,
  type Rubrique,
} from "./navigation";

/**
 * Sidebar: the six sections, drawn by hand. The active one is lighter, in
 * medium weight, its icon in the accent, with an accent stroke that slides
 * from row to row.
 */
export const BarreLaterale = () => {
  const { t } = useTranslation("commun");
  const rubrique = useNavigation((s) => s.rubrique);
  const aller = useNavigation((s) => s.aller);
  // The comet plays on a section the user just picked, not on first paint.
  const [choisie, setChoisie] = useState<Rubrique | null>(null);
  const index = RUBRIQUES.indexOf(rubrique);

  return (
    <nav
      aria-label={t("rubriques.nom")}
      data-coquille="barre-laterale"
      className="flex w-barre shrink-0 flex-col border-r border-arete-filet pt-titre"
    >
      <ul className="relative flex flex-1 flex-col gap-fin px-petit pt-moyen">
        <li
          aria-hidden="true"
          style={{
            translate: `0 calc(${index} * (var(--spacing-rangee-rubrique) + var(--spacing-fin)))`,
          }}
          className="mouvement-doux pointer-events-none absolute top-[calc(var(--spacing-moyen)+(var(--spacing-rangee-rubrique)-16px)/2)] left-petit h-4 w-fil rounded-full bg-accent-obsidienne transition-[translate]"
        />
        {RUBRIQUES.map((r) => {
          const actif = r === rubrique;
          return (
            <li key={r}>
              <button
                type="button"
                aria-current={actif ? "page" : undefined}
                onClick={() => {
                  setChoisie(r);
                  aller(r);
                }}
                className={cx(
                  "focus-contour mouvement-doux group flex h-rangee-rubrique w-full cursor-pointer items-center gap-petit rounded-controle px-[10px] text-corps transition-colors",
                  actif
                    ? "bg-surface-choisie font-medium text-encre-titre"
                    : "text-encre-corps hover:bg-surface-effleuree",
                )}
              >
                <Icone
                  symbole={SYMBOLES_RUBRIQUES[r]}
                  comete={actif && choisie === r}
                  className={cx(
                    "mouvement-doux transition-colors",
                    actif
                      ? "text-accent-obsidienne"
                      : "text-encre-second group-hover:text-encre-corps",
                  )}
                />
                {t(`rubriques.${r}.titre`)}
              </button>
            </li>
          );
        })}
      </ul>
      <Pied />
    </nav>
  );
};

/**
 * Foot of the sidebar, visible from every section: the alerts still active
 * (they open the full list) and the reminder of the dictation shortcut.
 */
const Pied = () => {
  const { t } = useTranslation("commun");
  const osType = useOsType();
  const { getSetting } = useSettings();
  const raccourci = getSetting("bindings")?.transcribe?.current_binding;
  const touches = raccourci
    ? keycapLabels(raccourci, osType).map((touche) =>
        touche === "Space" ? t("raccourcis.espace") : touche,
      )
    : [];
  const alertes = useNoticeStore(
    (s) => s.notices.length + s.local.filter((n) => n.kept).length,
  );
  const panneauOuvert = useNoticeStore((s) => s.panelOpen);
  const ouvrirPanneau = useNoticeStore((s) => s.openPanel);
  const fermerPanneau = useNoticeStore((s) => s.hide);
  const setPiedAffiche = useNoticeStore((s) => s.setFooterShown);

  // The notice card anchors to the bottom while the shell is on screen.
  useEffect(() => {
    setPiedAffiche(true);
    return () => setPiedAffiche(false);
  }, [setPiedAffiche]);

  return (
    <div className="flex flex-col items-start gap-petit px-[20px] pt-moyen pb-large">
      {alertes > 0 && (
        <button
          type="button"
          data-notices
          aria-expanded={panneauOuvert}
          onClick={panneauOuvert ? fermerPanneau : ouvrirPanneau}
          className="focus-contour flex h-6 cursor-pointer items-center gap-demi rounded-controle text-mention text-encre-titre underline underline-offset-2"
        >
          <Icone symbole="exclamationmark.triangle" cote={12} />
          {t("alertes", { count: alertes })}
        </button>
      )}
      {raccourci && (
        <p className="flex items-center gap-petit text-mention text-encre-second">
          <span
            className="inline-flex items-center gap-serre"
            aria-hidden="true"
          >
            {touches.map((touche, i) => (
              <Touche key={i} libelle={touche} />
            ))}
          </span>
          <span className="sr-only">{touches.join(" ")}</span>
          {t("raccourcis.dicter")}
        </p>
      )}
    </div>
  );
};
