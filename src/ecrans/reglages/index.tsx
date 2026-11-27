import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { DebugSettings } from "@/components/settings";
import { useSettings } from "@/hooks/useSettings";
import { useNavigation } from "@/app/navigation";
import type { OutilsDebug } from "@/app/ecrans";
import { ChampRecherche, cx, Page } from "@/ui";
import { LIBELLES, SECTIONS, plier, type SectionReglages } from "./recherche";
import { APropos } from "./sections/APropos";
import { Avance } from "./sections/Avance";
import { Dictee } from "./sections/Dictee";
import { Fichiers } from "./sections/Fichiers";
import { Historique } from "./sections/Historique";
import { Raccourcis } from "./sections/Raccourcis";
import { Reunions } from "./sections/Reunions";
import { Texte } from "./sections/Texte";

const CORPS: Record<SectionReglages, () => ReactNode> = {
  dictee: () => <Dictee />,
  raccourcis: () => <Raccourcis />,
  texte: () => <Texte />,
  fichiers: () => <Fichiers />,
  reunions: () => <Reunions />,
  historique: () => <Historique />,
  avance: () => <Avance />,
  apropos: () => <APropos />,
};

const estSection = (v: string | null): v is SectionReglages =>
  SECTIONS.some((s) => s === v);

/**
 * The Mac's Settings page: a fixed contents on the left with its search, the
 * sections one after the other on the right. Everything saves as it is
 * changed. Debug tools, when debug mode is on, close the page.
 */
export const EcranReglages = ({ outils }: { outils: OutilsDebug }) => {
  const { t } = useTranslation("reglages");
  const { t: tc } = useTranslation("commun");
  const { settings } = useSettings();
  const element = useNavigation((s) => s.element);
  const [cherche, setCherche] = useState("");
  const [courante, setCourante] = useState<SectionReglages>("dictee");
  const defilement = useRef<HTMLDivElement>(null);
  const ancres = useRef(new Map<string, HTMLElement>());
  const pause = useRef(false);

  const sections = useMemo(
    () => [...SECTIONS, ...(settings?.debug_mode ? (["debug"] as const) : [])],
    [settings?.debug_mode],
  );

  const aller = (id: string) => {
    const ancre = ancres.current.get(id);
    if (!ancre || !defilement.current) return;
    // The click decides the highlight: the scroll that follows must not undo it.
    pause.current = true;
    setCourante(id as SectionReglages);
    defilement.current.scrollTo({
      top: ancre.offsetTop - defilement.current.offsetTop,
      behavior: window.matchMedia("(prefers-reduced-motion: reduce)").matches
        ? "auto"
        : "smooth",
    });
    window.setTimeout(() => (pause.current = false), 600);
  };

  // A link from elsewhere (`aller("reglages", "raccourcis")`).
  useEffect(() => {
    if (estSection(element)) aller(element);
  }, [element]);

  const surDefilement = () => {
    const zone = defilement.current;
    if (!zone || pause.current) return;
    let choisie: string = SECTIONS[0];
    for (const id of sections) {
      const ancre = ancres.current.get(id);
      if (ancre && ancre.offsetTop - zone.offsetTop <= zone.scrollTop + 48)
        choisie = id;
    }
    if (zone.scrollTop + zone.clientHeight >= zone.scrollHeight - 2)
      choisie = sections[sections.length - 1];
    setCourante(choisie as SectionReglages);
  };

  const trouvees = useMemo(() => {
    const c = plier(cherche);
    return SECTIONS.flatMap((s) => {
      if (!c) return [{ id: s, reglages: [] as string[] }];
      const reglages = LIBELLES[s]
        .map((cle) => t(cle))
        .filter((libelle) => plier(libelle).includes(c));
      return reglages.length || plier(t(`sections.${s}.nom`)).includes(c)
        ? [{ id: s, reglages }]
        : [];
    });
  }, [cherche, t]);

  const surRecherche = (valeur: string) => {
    setCherche(valeur);
    const c = plier(valeur);
    if (!c) return;
    const premiere = SECTIONS.find((s) =>
      LIBELLES[s].some((cle) => plier(t(cle)).includes(c)),
    );
    if (premiere) aller(premiere);
  };

  return (
    <Page
      titre={tc("rubriques.reglages.titre")}
      sousTitre={tc("rubriques.reglages.sousTitre")}
      large
      fixe
    >
      <div className="flex min-h-0 flex-1 gap-page">
        <nav
          aria-label={t("sommaire.nom")}
          className="flex w-[212px] shrink-0 flex-col gap-fin"
        >
          <div className="pb-petit">
            <ChampRecherche
              valeur={cherche}
              onChange={surRecherche}
              invite={t("sommaire.chercher")}
              largeur={212}
            />
          </div>
          {trouvees.length === 0 && (
            <p className="px-[10px] py-[7px] text-corps text-encre-second">
              {t("sommaire.aucun")}
            </p>
          )}
          {trouvees.map(({ id, reglages }) => {
            const active = courante === id;
            return (
              <button
                key={id}
                type="button"
                aria-current={active ? "true" : undefined}
                onClick={() => aller(id)}
                className={cx(
                  "focus-contour mouvement-doux flex w-full cursor-pointer flex-col items-start rounded-controle px-[10px] py-[7px] text-start",
                  active ? "bg-surface-choisie" : "hover:bg-surface-effleuree",
                )}
              >
                <span
                  className={cx(
                    "text-corps",
                    active
                      ? "font-medium text-encre-titre"
                      : "text-encre-corps",
                  )}
                >
                  {t(`sections.${id}.nom`)}
                </span>
                {reglages.length === 0 ? (
                  <span className="text-corps text-encre-second">
                    {t(`sections.${id}.detail`)}
                  </span>
                ) : (
                  reglages.slice(0, 3).map((r) => (
                    <span
                      key={r}
                      className="pt-[3px] text-corps text-encre-second"
                    >
                      {r}
                    </span>
                  ))
                )}
              </button>
            );
          })}
        </nav>
        <div
          ref={defilement}
          onScroll={surDefilement}
          className="min-h-0 flex-1 overflow-y-auto"
        >
          <div className="flex max-w-[640px] flex-col gap-chapitre pr-page pb-[40vh]">
            {sections.map((id) => (
              <section
                key={id}
                aria-labelledby={`reglages-${id}`}
                ref={(el) => {
                  if (el) ancres.current.set(id, el);
                  else ancres.current.delete(id);
                }}
                className="flex flex-col gap-bloc"
              >
                <h2
                  id={`reglages-${id}`}
                  className="text-titre-section text-encre-titre"
                >
                  {t(`sections.${id}.nom`)}
                </h2>
                <div className="flex flex-col gap-large">
                  {id === "debug" ? <DebugSettings {...outils} /> : CORPS[id]()}
                </div>
              </section>
            ))}
          </div>
        </div>
      </div>
    </Page>
  );
};
