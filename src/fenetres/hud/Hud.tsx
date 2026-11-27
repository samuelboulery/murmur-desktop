// Dictation HUD, the `recording_overlay` window (Mac: Fenetre.swift, VueFenetre).
// It takes no click: Esc cancels through the shortcut. Everything comes from
// `HudState`, `HudLevel` and the modes; nothing is decided here but the drawing.
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  commands,
  events,
  type AppSettings,
  type HudState,
  type Mode,
  type MurmurSettings,
} from "@/bindings";
import { Icone, Legende, Roue, Touche, cx } from "@/ui";
import {
  estMac,
  executer,
  phraseEchec,
  useEvenement,
  useMaintenant,
} from "../commun";
import {
  CLOCHE,
  barresAllumees,
  hauteurBarre,
  horloge,
  libelleRaccourci,
  mots,
  pousser,
  scinder,
} from "../regles";

/** Width of the bubble (Fenetre.swift, ApparenceFenetre.largeurClassique, largeurMini). */
const LARGEUR_CLASSIQUE = 392;
const LARGEUR_MINI = 180;
/** How long the mode list stays after the last "next mode" (Fenetre.swift, Fenetre.dureeChoix). */
export const DUREE_CHOIX_MS = 2000;

const reduireAnimations = () =>
  window.matchMedia("(prefers-reduced-motion: reduce)").matches;

/** The 22 bars: a wave crossing the bell, or the still gauge of reduced motion. */
const Jauge = ({
  onde,
  niveau,
  fixe,
  libelle,
}: {
  onde: number[];
  niveau: number;
  fixe: boolean;
  libelle: string;
}) => {
  const allumees = barresAllumees(niveau);
  return (
    <div
      role="meter"
      aria-label={libelle}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(niveau * 100)}
      className="flex h-5 items-center gap-fin"
      data-hud="jauge"
    >
      {CLOCHE.map((plafond, rang) => {
        const v = onde[rang] ?? 0;
        return fixe ? (
          <span
            key={rang}
            className={cx(
              "w-fin rounded-full",
              rang < allumees ? "bg-ambre-repli" : "bg-surface-piste",
            )}
            style={{ height: plafond }}
          />
        ) : (
          <span
            key={rang}
            className="mouvement-jauge w-fin rounded-full bg-ambre-repli transition-[height,opacity]"
            style={{
              height: hauteurBarre(plafond, v),
              opacity: 0.26 + 0.74 * v,
            }}
          />
        );
      })}
    </div>
  );
};

interface Consigne {
  raccourci: string | null;
  suite: string;
}

export const Hud = () => {
  const { t } = useTranslation("fenetres");
  const [hud, setHud] = useState<HudState | null>(null);
  const [niveau, setNiveau] = useState(0);
  const [onde, setOnde] = useState<number[]>(() => CLOCHE.map(() => 0));
  const [modes, setModes] = useState<Mode[]>([]);
  const [reglages, setReglages] = useState<AppSettings | null>(null);
  const [murmur, setMurmur] = useState<MurmurSettings | null>(null);
  const [choix, setChoix] = useState(false);
  const [echec, setEchec] = useState<string | null>(null);
  const [fixe, setFixe] = useState(reduireAnimations);
  const minuteurChoix = useRef<ReturnType<typeof setTimeout>>();
  const mac = estMac();

  const phaseRecue = useRef<string | null>(null);

  const recevoir = (etat: HudState) => {
    // A new dictation starts with a flat wave (Fenetre.swift, afficher(.ecoute)).
    if (
      etat.phase.state === "listening" &&
      phaseRecue.current !== "listening"
    ) {
      setOnde(CLOCHE.map(() => 0));
      setNiveau(0);
    }
    phaseRecue.current = etat.phase.state;
    setHud(etat);
    clearTimeout(minuteurChoix.current);
    if (etat.mode_list && etat.phase.state === "listening") {
      setChoix(true);
      minuteurChoix.current = setTimeout(() => setChoix(false), DUREE_CHOIX_MS);
    } else {
      // The list does not outlive listening (Fenetre.swift, afficher).
      setChoix(false);
    }
  };

  useEffect(() => {
    const surEchec = (e: Parameters<typeof phraseEchec>[1]) =>
      setEchec(phraseEchec(t, e));
    executer("get_hud_state", commands.getHudState(), surEchec).then(
      (etat) => etat && recevoir(etat),
    );
    executer("list_modes", commands.listModes(), surEchec).then(
      (m) => m && setModes(m.modes),
    );
    executer("get_app_settings", commands.getAppSettings(), surEchec).then(
      (r) => r && setReglages(r),
    );
    executer(
      "get_murmur_settings",
      commands.getMurmurSettings(),
      surEchec,
    ).then((m) => m && setMurmur(m));
    const media = window.matchMedia("(prefers-reduced-motion: reduce)");
    const suivre = () => setFixe(media.matches);
    media.addEventListener("change", suivre);
    return () => {
      media.removeEventListener("change", suivre);
      clearTimeout(minuteurChoix.current);
    };
    // Read once at mount; events keep it current.
  }, []);

  useEvenement(events.hudState, recevoir);
  useEvenement(events.hudLevel, ({ level }) => {
    const n = Math.min(Math.max(level, 0), 1);
    setNiveau(n);
    setOnde((o) => pousser(o, n));
  });
  useEvenement(events.modesChanged, (m) => setModes(m.modes));
  useEvenement(events.murmurSettingsChanged, (m) => setMurmur(m.settings));

  const phase = hud?.phase;
  const ecoute = phase?.state === "listening";
  const maintenant = useMaintenant(ecoute && hud?.listening_since_ms != null);
  const mini = reglages?.overlay_style === "minimal";
  const largeur = mini ? LARGEUR_MINI : LARGEUR_CLASSIQUE;
  const enHaut = reglages?.overlay_position === "top";

  // Nothing to draw: the window is hidden by Rust, keep the page empty.
  if (!hud && !echec) return null;
  if (phase?.state === "hidden" && !echec) return null;

  const touche =
    libelleRaccourci(reglages?.bindings?.transcribe?.current_binding, mac) ??
    t("hud.laTouche");
  const consigne: Consigne = (() => {
    const fin =
      reglages?.shortcut_activation === "toggle"
        ? t("hud.finir", { touche })
        : t("hud.garder", { touche });
    const suivant = libelleRaccourci(murmur?.dictation.next_mode_shortcut, mac);
    return suivant
      ? { raccourci: suivant, suite: t("hud.modeSuivant", { fin }) }
      : { raccourci: null, suite: fin.charAt(0).toUpperCase() + fin.slice(1) };
  })();
  // The mode of this dictation; a raw mode has no name, it is the raw one.
  const choisi = Math.max(
    0,
    hud?.mode_name
      ? modes.findIndex((m) => m.name === hud.mode_name)
      : modes.findIndex((m) => (m.processing ?? "raw") === "raw"),
  );
  const apercu =
    !mini &&
    hud?.preview &&
    (phase?.state === "listening" || phase?.state === "transcribing")
      ? hud.preview
      : null;
  const dureeSon = hud?.audio_ms ? horloge(hud.audio_ms / 1000) : null;

  const ligne = (() => {
    if (echec) {
      return (
        <div className="flex items-center gap-petit text-encre-titre">
          <Icone symbole="exclamationmark.triangle" cote={14} />
          <span>{echec}</span>
        </div>
      );
    }
    if (phase?.state === "error") {
      return (
        <div className="flex items-center gap-petit text-encre-titre">
          <Icone symbole="exclamationmark.triangle" cote={14} />
          <span className="min-w-0 flex-1">{scinder(phase.message).titre}</span>
        </div>
      );
    }
    if (
      phase?.state === "formatting" ||
      (phase?.state === "transcribing" && !apercu)
    ) {
      const libelle =
        phase.state === "formatting"
          ? `${hud?.mode_name ?? t("hud.miseEnForme")}…`
          : t("hud.transcription");
      return (
        <div className="flex items-center gap-petit">
          <Roue libelle={libelle} />
          <span className="min-w-0 flex-1 truncate">{libelle}</span>
          {dureeSon && (
            <span className="text-second tabular-nums text-encre-second">
              {t("hud.deSon", { duree: dureeSon })}
            </span>
          )}
        </div>
      );
    }
    if (apercu) {
      // Two lines at most, the last ones: bottom-aligned, clipped at the top.
      return (
        <p
          className="flex max-h-10 flex-col justify-end overflow-hidden leading-5"
          data-hud="apercu"
        >
          <span>{apercu}</span>
        </p>
      );
    }
    return (
      <div className="flex items-center gap-petit">
        <span
          aria-hidden
          className="mouvement-jauge flex shrink-0 text-ambre-repli transition-[opacity,scale]"
          style={{
            opacity: 0.72 + 0.28 * niveau,
            scale: fixe ? 1 : 1 + 0.12 * niveau,
          }}
        >
          <Icone symbole="mic" cote={14} />
        </span>
        <Jauge
          onde={onde}
          niveau={niveau}
          fixe={fixe}
          libelle={t("hud.niveauMicro")}
        />
        <span className="flex-1" />
        {!mini && hud?.mode_name && (
          <span className="truncate rounded-[6px] bg-surface-repos px-[7px] py-fin text-mention font-semibold">
            {hud.mode_name}
          </span>
        )}
        {hud?.listening_since_ms != null && (
          <span
            className="text-second tabular-nums"
            aria-label={t("hud.duree")}
          >
            {horloge((maintenant - hud.listening_since_ms) / 1000)}
          </span>
        )}
      </div>
    );
  })();

  const pied = (() => {
    if (echec) return null;
    if (choix && ecoute && modes.length > 0) {
      return (
        <div
          className="flex flex-col gap-fin"
          aria-label={t("hud.mode", { nom: modes[choisi]?.name ?? "" })}
          role="group"
        >
          <div className="pb-fin">
            <Legende>{t("hud.changerDeMode")}</Legende>
          </div>
          {modes.map((m, rang) => (
            <div
              key={m.id}
              aria-current={rang === choisi || undefined}
              className={cx(
                "relative flex items-center gap-petit rounded-controle py-demi pl-[10px] pr-petit",
                rang === choisi && "bg-surface-choisie",
              )}
            >
              {rang === choisi && (
                <span className="absolute left-0 h-4 w-fil rounded-full bg-accent-obsidienne" />
              )}
              <span className="w-[9px] text-mention tabular-nums text-encre-faible">
                {rang + 1}
              </span>
              <span
                className={cx(
                  "truncate",
                  rang === choisi ? "text-encre-titre" : "text-encre-corps",
                )}
              >
                {m.name}
              </span>
            </div>
          ))}
          <div className="flex items-center gap-demi pt-serre">
            {consigne.raccourci && <Touche libelle={consigne.raccourci} />}
            <span className="truncate text-mention text-encre-faible">
              {consigne.suite}
            </span>
          </div>
        </div>
      );
    }
    if (phase?.state === "error") {
      const { detail } = scinder(phase.message);
      return detail ? (
        <p className="text-mention text-encre-second">{detail}</p>
      ) : null;
    }
    if (phase?.state === "formatting") {
      return (
        <div
          role="progressbar"
          aria-label={t("hud.miseEnForme")}
          className="h-1 overflow-hidden rounded-full bg-surface-selection"
        >
          <div className="h-full w-1/3 animate-[barre-indeterminee_1.4s_ease-in-out_infinite] rounded-full bg-accent-obsidienne motion-reduce:w-full motion-reduce:opacity-40" />
        </div>
      );
    }
    if (apercu && mots(apercu) > 0) {
      return (
        <div className="flex items-center gap-petit text-mention">
          <span className="text-encre-faible">{t("hud.colle")}</span>
          <span className="flex-1" />
          <span className="tabular-nums text-encre-second">
            {t("hud.mots", { count: mots(apercu) })}
          </span>
        </div>
      );
    }
    return null;
  })();

  return (
    <div
      className={cx(
        "flex h-screen w-screen justify-center p-large",
        enHaut ? "items-start" : "items-end",
      )}
    >
      <div
        data-fenetre="hud"
        data-phase={echec ? "echec" : phase?.state}
        role="status"
        aria-live="polite"
        className="surface-taillee mouvement-doux overflow-hidden rounded-carte text-corps text-encre-corps shadow-flottant transition-[opacity,scale] starting:scale-96 starting:opacity-0"
        style={{ width: largeur }}
      >
        <div className="px-large py-moyen">{ligne}</div>
        {pied && (
          <div className="mouvement-doux border-t border-arete-filet px-large pb-petit pt-petit transition-opacity starting:opacity-0">
            {pied}
          </div>
        )}
      </div>
    </div>
  );
};
