import { convertFileSrc } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";
import type { MeetingTrackFile } from "@/bindings";
import { vitesseSuivante } from "../logique";

/**
 * Plays the project's tracks together (a meeting has "Moi" and "Autres"; a
 * file has one). The first track keeps the time. Mac: the player of
 * VueFichiers, `lire(depuis:)`.
 */
export const useLecteur = (tracks: MeetingTrackFile[]) => {
  const sons = useRef<HTMLAudioElement[]>([]);
  const [lecture, setLecture] = useState(false);
  const [tempsMs, setTempsMs] = useState(0);
  const [vitesse, setVitesse] = useState(1);
  const [erreur, setErreur] = useState<string | null>(null);
  const vitesseRef = useRef(vitesse);
  vitesseRef.current = vitesse;
  const cle = tracks.map((t) => t.path).join("\n");

  const arreter = useCallback(() => {
    for (const s of sons.current) {
      s.pause();
      s.removeAttribute("src");
      s.load();
    }
    sons.current = [];
    setLecture(false);
    setTempsMs(0);
  }, []);

  useEffect(() => arreter, [cle, arreter]);

  const preparer = useCallback(() => {
    if (sons.current.length === 0 && tracks.length > 0) {
      sons.current = tracks.map((t) => {
        const a = new Audio(convertFileSrc(t.path));
        a.preload = "auto";
        a.defaultPlaybackRate = vitesseRef.current;
        a.addEventListener("error", () => {
          setErreur(t.path);
          setLecture(false);
        });
        return a;
      });
      sons.current[0].addEventListener("ended", () => setLecture(false));
    }
    return sons.current;
  }, [tracks]);

  // Position, 10 times a second while playing.
  useEffect(() => {
    if (!lecture) return;
    const id = setInterval(() => {
      const t = sons.current[0]?.currentTime;
      if (t !== undefined && Number.isFinite(t))
        setTempsMs(Math.round(t * 1000));
    }, 100);
    return () => clearInterval(id);
  }, [lecture]);

  const jouer = useCallback(
    async (depuisMs?: number) => {
      const liste = preparer();
      if (liste.length === 0) return;
      setErreur(null);
      for (const s of liste) {
        if (depuisMs !== undefined) s.currentTime = depuisMs / 1000;
        s.playbackRate = vitesseRef.current;
      }
      if (depuisMs !== undefined) setTempsMs(depuisMs);
      try {
        await Promise.all(liste.map((s) => s.play()));
        setLecture(true);
      } catch (e) {
        console.error("playback failed:", e);
        setErreur(e instanceof Error ? e.message : String(e));
        setLecture(false);
      }
    },
    [preparer],
  );

  const pause = useCallback(() => {
    for (const s of sons.current) s.pause();
    setLecture(false);
  }, []);

  const changerVitesse = (plus: boolean) => {
    const v = vitesseSuivante(vitesse, plus);
    setVitesse(v);
    for (const s of sons.current) {
      s.defaultPlaybackRate = v;
      s.playbackRate = v;
    }
  };

  return {
    possible: tracks.length > 0,
    lecture,
    tempsMs,
    vitesse,
    erreur,
    basculer: () => (lecture ? pause() : void jouer()),
    lireDepuis: (ms: number) => void jouer(ms),
    changerVitesse,
  };
};
