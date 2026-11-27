import { Check } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { LibraryItem } from "@/bindings";
import { Icone, Menu, cx, type ElementMenu } from "@/ui";
import { duree, motsDe, pastilles } from "./logique";

/** Subtitle of a row: source name, date, duration, words, favorites (Mac: `sousTitre`). */
export const sousTitre = (
  p: LibraryItem,
  langue: string,
  t: (cle: string, o?: Record<string, unknown>) => string,
) => {
  const date = new Intl.DateTimeFormat(langue, {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(new Date(p.modified_at));
  const parties = [date];
  if (p.duration_secs != null) parties.push(duree(p.duration_secs));
  parties.push(t("ligne.mots", { count: p.word_count }));
  if (p.favorites > 0) parties.push(t("ligne.favoris", { count: p.favorites }));
  if (p.source_name && p.source_name !== p.title)
    parties.unshift(p.source_name);
  return parties.join(" · ");
};

export { motsDe };

/** One project of the library: a button (Space opens it) and its menu. */
export const LigneProjet = ({
  projet,
  tagsConnus,
  surOuvrir,
  surRenommer,
  surNouvelleEtiquette,
  surBasculerTag,
  surReveler,
  surCorbeille,
}: {
  projet: LibraryItem;
  tagsConnus: string[];
  surOuvrir: () => void;
  surRenommer: () => void;
  surNouvelleEtiquette: () => void;
  surBasculerTag: (tag: string) => void;
  surReveler: () => void;
  surCorbeille: () => void;
}) => {
  const { t, i18n } = useTranslation("transcriptions");
  const langue = new Intl.DisplayNames([i18n.language], { type: "language" });
  const nomLangue = (() => {
    try {
      return langue.of(projet.language) ?? projet.language;
    } catch {
      return projet.language;
    }
  })();
  const elements: ElementMenu[] = [
    { libelle: t("menu.ouvrir"), action: surOuvrir },
    { libelle: t("menu.renommer"), action: surRenommer },
    ...tagsConnus.map((tag) => ({
      libelle: tag,
      action: () => surBasculerTag(tag),
      icone: projet.tags.includes(tag) ? (
        <Check size={12} aria-hidden="true" />
      ) : (
        <span className="w-[12px]" />
      ),
    })),
    { libelle: t("etiquettes.nouvelle"), action: surNouvelleEtiquette },
    {
      libelle: t("menu.reveler"),
      action: surReveler,
      desactive: !projet.source_name,
    },
    { libelle: t("menu.corbeille"), action: surCorbeille },
  ];
  return (
    <div className="group relative">
      <button
        type="button"
        onClick={surOuvrir}
        className="focus-contour mouvement-doux flex min-h-[48px] w-full cursor-pointer items-baseline gap-moyen rounded-carte px-large py-moyen text-left transition-colors hover:bg-surface-effleuree"
      >
        <Icone
          symbole="doc.text"
          cote={14}
          className={cx(
            "shrink-0 translate-y-[2px]",
            projet.favorites > 0
              ? "text-accent-obsidienne"
              : "text-encre-faible",
          )}
        />
        <span className="flex min-w-0 flex-1 flex-col gap-fin">
          <span className="truncate text-corps text-encre-corps">
            {projet.title}
          </span>
          <span className="truncate text-second text-encre-faible">
            {sousTitre(projet, i18n.language, t)}
          </span>
        </span>
        <span className="flex gap-serre">
          {pastilles(projet.tags).map((tag) => (
            <span
              key={tag}
              className="max-w-[120px] truncate rounded-full bg-surface-repos px-demi py-fin text-mention text-encre-second"
            >
              {tag}
            </span>
          ))}
        </span>
        <span className="w-[64px] shrink-0 text-right text-second text-encre-faible">
          {nomLangue}
        </span>
        <span className="w-controle shrink-0" aria-hidden="true" />
      </button>
      <div className="absolute inset-y-0 right-moyen flex items-center opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 mouvement-doux transition-opacity">
        <Menu
          titre={t("menu.actions", { titre: projet.title })}
          icone={<Icone symbole="ellipsis.circle" cote={14} />}
          elements={elements}
          alignement="droite"
        />
      </div>
    </div>
  );
};
