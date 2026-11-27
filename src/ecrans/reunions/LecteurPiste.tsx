import { Pause, Play } from "lucide-react";
import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Bouton } from "@/ui";
import { urlFichier } from "./appel";
import { horloge } from "./liste";

/**
 * Player of one audio track of a meeting: play and pause, a seek bar, the
 * time. The file is loaded only when played (`preload="none"`); a failure to
 * read it is said, not swallowed.
 */
export const LecteurPiste = ({
  piste,
  chemin,
  dureeSecs,
}: {
  piste: string;
  chemin: string;
  dureeSecs: number | null;
}) => {
  const { t } = useTranslation("reunions");
  const audio = useRef<HTMLAudioElement>(null);
  const [joue, setJoue] = useState(false);
  const [temps, setTemps] = useState(0);
  const [duree, setDuree] = useState(dureeSecs ?? 0);
  const [erreur, setErreur] = useState(false);

  const basculer = () => {
    const el = audio.current;
    if (!el) return;
    if (el.paused) {
      el.play().catch((e: unknown) => {
        console.error("audio play failed:", e);
        setErreur(true);
      });
    } else el.pause();
  };

  return (
    <div className="flex items-center gap-moyen px-large py-petit">
      <span className="w-[64px] shrink-0 text-corps text-encre-corps">
        {piste}
      </span>
      <Bouton
        variante="icone"
        aria-label={t(joue ? "audio.pause" : "audio.lire", { piste })}
        onClick={basculer}
        icone={
          joue ? (
            <Pause size={14} aria-hidden="true" />
          ) : (
            <Play size={14} aria-hidden="true" />
          )
        }
      />
      <input
        type="range"
        aria-label={t("audio.position", { piste })}
        min={0}
        max={Math.max(duree, 1)}
        step={1}
        value={Math.min(temps, Math.max(duree, 1))}
        onChange={(e) => {
          const v = Number(e.target.value);
          if (audio.current) audio.current.currentTime = v;
          setTemps(v);
        }}
        className="focus-contour min-w-0 flex-1 cursor-pointer accent-accent-obsidienne"
      />
      <span className="w-[88px] shrink-0 text-right text-second tabular-nums text-encre-second">
        {horloge(temps)} / {horloge(duree)}
      </span>
      {erreur && (
        <span role="alert" className="text-second text-encre-titre">
          {t("audio.erreur")}
        </span>
      )}
      <audio
        ref={audio}
        preload="none"
        src={urlFichier(chemin) || undefined}
        onPlay={() => setJoue(true)}
        onPause={() => setJoue(false)}
        onEnded={() => setJoue(false)}
        onError={() => setErreur(true)}
        onLoadedMetadata={(e) => {
          if (Number.isFinite(e.currentTarget.duration))
            setDuree(e.currentTarget.duration);
        }}
        onTimeUpdate={(e) => setTemps(e.currentTarget.currentTime)}
      />
    </div>
  );
};
