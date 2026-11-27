import { Flag } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { SegmentView } from "@/bindings";
import { Bouton, Groupe } from "@/ui";
import { horloge, lignesNotes, rangVoix } from "./liste";

const POINTS = [
  "bg-voix-1",
  "bg-voix-2",
  "bg-voix-3",
  "bg-voix-4",
  "bg-voix-5",
  "bg-voix-6",
];

export const idSegment = (i: number) => `segment-${i}`;

/**
 * Notebook notes and the favorite points ("repères") of the meeting. A click
 * brings the transcript to that moment without playing anything.
 */
export const NotesEtReperes = ({
  notes,
  segments,
  surAller,
}: {
  notes: string | null;
  segments: SegmentView[];
  surAller: (rang: number | null, ms: number | null) => void;
}) => {
  const { t } = useTranslation("reunions");
  const lignes = lignesNotes(notes);
  const reperes = segments
    .map((s, i) => ({ s, i }))
    .filter(({ s }) => s.favorite);
  if (lignes.length === 0 && reperes.length === 0) return null;
  const ligne = (
    cle: string,
    temps: string | null,
    texte: string,
    action: (() => void) | null,
  ) => {
    const contenu = (
      <>
        <span className="w-[56px] shrink-0 text-second tabular-nums text-encre-faible">
          {temps ?? ""}
        </span>
        <span className="min-w-0 flex-1 text-corps text-encre-corps">
          {texte}
        </span>
      </>
    );
    return action ? (
      <button
        key={cle}
        type="button"
        onClick={action}
        title={t("notes.aller")}
        className="focus-contour mouvement-doux flex w-full cursor-pointer items-baseline gap-moyen px-large py-petit text-left hover:bg-surface-effleuree"
      >
        {contenu}
      </button>
    ) : (
      <div
        key={cle}
        className="flex items-baseline gap-moyen px-large py-petit"
      >
        {contenu}
      </div>
    );
  };
  return (
    <Groupe titre={t("notes.titre")}>
      {lignes.map((l, i) =>
        ligne(
          `n${i}`,
          l.ms === null ? null : horloge(l.ms / 1000),
          l.texte,
          l.ms === null ? null : () => surAller(null, l.ms),
        ),
      )}
      {reperes.map(({ s, i }) =>
        ligne(
          `r${i}`,
          horloge(s.start_ms / 1000),
          `${t("notes.repere")} : ${s.text}`,
          () => surAller(i, null),
        ),
      )}
    </Groupe>
  );
};

/** Transcript with speaker and time (Mac: the segments of VueFichiers). */
export const Transcription = ({
  segments,
  voix,
  actif,
  surCopier,
}: {
  segments: SegmentView[];
  voix: string[];
  /** Segment a note or a point just brought into view. */
  actif: number | null;
  surCopier: () => void;
}) => {
  const { t } = useTranslation("reunions");
  return (
    <Groupe titre={t("transcription.titre")}>
      {segments.length === 0 ? (
        <p className="px-large py-moyen text-corps text-encre-second">
          {t("transcription.vide")}
        </p>
      ) : (
        <>
          <div className="flex px-large py-moyen">
            <Bouton onClick={surCopier}>{t("transcription.copier")}</Bouton>
          </div>
          <ol className="select-text">
            {segments.map((s, i) => (
              <li
                key={`${s.start_ms}-${i}`}
                id={idSegment(i)}
                className={
                  i === actif
                    ? "flex gap-moyen bg-surface-selection px-large py-demi"
                    : "flex gap-moyen px-large py-demi"
                }
              >
                <span className="w-[56px] shrink-0 pt-fin text-second tabular-nums text-encre-faible">
                  {horloge(s.start_ms / 1000)}
                </span>
                <p className="min-w-0 flex-1 text-corps text-encre-corps">
                  {s.speaker && (
                    <span className="mr-petit inline-flex items-center gap-demi font-medium text-encre-carte">
                      <span
                        aria-hidden="true"
                        className={`size-2 rounded-full ${POINTS[rangVoix(voix, s.speaker) - 1]}`}
                      />
                      {s.speaker}
                      {t("transcription.separateur")}
                    </span>
                  )}
                  {s.text}
                  {s.favorite && (
                    <Flag
                      size={11}
                      aria-label={t("transcription.favori")}
                      className="ml-petit inline text-encre-second"
                    />
                  )}
                </p>
              </li>
            ))}
          </ol>
        </>
      )}
    </Groupe>
  );
};
