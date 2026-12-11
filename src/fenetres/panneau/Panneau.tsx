// Tray panel, the `panneau` window (Mac: PanneauMenu.swift, VueMenu): what
// one comes to the tray icon for. Dictation state, the meeting, the active
// mode, the last dictation, then open, settings, quit. The Mac's live captions
// and quick transcription are out of scope and not shown.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Check, CircleDot, Copy, FilePlus, Power, Square } from "lucide-react";
import {
  commands,
  events,
  type ApiError,
  type AppSettings,
  type Dictation,
  type EngineState,
  type HudState,
  type MainRoute,
  type MeetingsState,
  type Mode,
} from "@/bindings";
import {
  Bandeau,
  Bouton,
  Icone,
  Legende,
  Touches,
  cx,
  type Symbole,
} from "@/ui";
import {
  estMac,
  executer,
  phraseEchec,
  useEvenement,
  type Resultat,
} from "../commun";
import { aPlat, horloge, libelleRaccourci, phraseErreur } from "../regles";

/** Width of the panel (PanneauMenu.swift, VueMenu.largeur). */
export const LARGEUR_PANNEAU = 308;
/** How long "Copié" stays (PanneauMenu.swift, derniere). */
const DUREE_COPIE_MS = 1500;

/** Icon keys of `Mode::icon` to the drawn icons; an unknown key shows the default. */
const ICONES_MODES: Record<string, Symbole> = {
  mic: "mic",
  message: "bubble.left",
  mail: "envelope",
  note: "note.text",
  list: "list.bullet",
  terminal: "terminal",
  brain: "brain",
  globe: "globe",
  wand: "wand.and.sparkles",
  text: "text.append",
};

const PREMIERE_PAGE = { search: null, trashed: false, cursor: null, limit: 1 };

export const Panneau = () => {
  const { t, i18n } = useTranslation("fenetres");
  const [hud, setHud] = useState<HudState | null>(null);
  const [moteur, setMoteur] = useState<EngineState | null>(null);
  const [reunions, setReunions] = useState<MeetingsState | null>(null);
  const [modes, setModes] = useState<Mode[]>([]);
  const [actif, setActif] = useState<string | null>(null);
  const [reglages, setReglages] = useState<AppSettings | null>(null);
  const [derniere, setDerniere] = useState<Dictation | null>(null);
  const [copie, setCopie] = useState(false);
  const [echec, setEchec] = useState<string | null>(null);
  const mac = estMac();

  const surEchec = (e: ApiError | string) => setEchec(phraseEchec(t, e));
  const lancer = (nom: string, appel: Promise<Resultat<unknown>>) => {
    setEchec(null);
    return executer(nom, appel, surEchec);
  };
  const lireDerniere = () =>
    executer(
      "list_dictations",
      commands.listDictations(PREMIERE_PAGE),
      surEchec,
    ).then((p) => p && setDerniere(p.entries[0] ?? null));

  useEffect(() => {
    executer("get_hud_state", commands.getHudState(), surEchec).then(
      (h) => h && setHud(h),
    );
    executer("get_engine_state", commands.getEngineState(), surEchec).then(
      (m) => m && setMoteur(m),
    );
    executer("list_modes", commands.listModes(), surEchec).then((m) => {
      if (!m) return;
      setModes(m.modes);
      setActif(m.active_id);
    });
    executer("get_app_settings", commands.getAppSettings(), surEchec).then(
      (r) => r && setReglages(r),
    );
    commands
      .getMeetingsState()
      .then(setReunions)
      .catch((e: unknown) => {
        console.error("fenetres: get_meetings_state threw", e);
        surEchec(String(e));
      });
    void lireDerniere();
    // Closes when it loses the keyboard, as the Mac's (PanneauMenu.swift, windowDidResignKey).
    const perdu = () =>
      void executer("close_window", commands.closeWindow("panneau"), surEchec);
    window.addEventListener("blur", perdu);
    return () => window.removeEventListener("blur", perdu);
    // Read once at mount; events keep it current.
  }, []);

  useEvenement(events.hudState, setHud);
  useEvenement(events.engineState, setMoteur);
  useEvenement(events.meetingsState, setReunions);
  useEvenement(events.modesChanged, (m) => {
    setModes(m.modes);
    setActif(m.active_id);
  });
  useEvenement(events.dictationHistoryChanged, () => void lireDerniere());

  useEffect(() => {
    if (!copie) return;
    const minuteur = setTimeout(() => setCopie(false), DUREE_COPIE_MS);
    return () => clearTimeout(minuteur);
  }, [copie]);

  /** Closes the panel, then opens the main window (PanneauMenu.swift, faire). */
  const ouvrir = async (route: MainRoute | null) => {
    await lancer("close_window", commands.closeWindow("panneau"));
    await lancer("open_main_window", commands.openMainWindow(route));
  };
  const quitter = async () => {
    await lancer("close_window", commands.closeWindow("panneau"));
    await lancer("quit_app", commands.quitApp());
  };

  // ⌘0 (Ctrl+0), ⌘, and ⌘Q as on the Mac; Escape closes.
  useEffect(() => {
    const clavier = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        void lancer("close_window", commands.closeWindow("panneau"));
        return;
      }
      if (!(mac ? e.metaKey : e.ctrlKey)) return;
      const action: Record<string, () => void> = {
        "0": () => void ouvrir(null),
        ",": () => void ouvrir({ screen: "settings", project_id: null }),
        q: () => void quitter(),
      };
      const faire = action[e.key.toLowerCase()];
      if (faire) {
        e.preventDefault();
        faire();
      }
    };
    window.addEventListener("keydown", clavier);
    return () => window.removeEventListener("keydown", clavier);
  });

  const phase = hud?.phase.state ?? "hidden";
  // At rest, the line says the engine (Mac: VuePrincipale.libelle, pastille).
  const repos = phase === "hidden" ? (moteur?.status.state ?? "ready") : null;
  const message = (() => {
    switch (hud?.phase.state) {
      case "listening":
        return t("panneau.ecoute");
      case "transcribing":
        return t("panneau.transcription");
      case "formatting":
        return `${hud.mode_name ?? t("hud.miseEnForme")}…`;
      case "error":
        return phraseErreur(hud.phase.message);
    }
    switch (moteur?.status.state) {
      case "missing":
        return t("panneau.sansModele");
      case "loading":
        return t("panneau.chargement");
      case "busy":
        return t("panneau.occupe");
      case "failed":
        return t("panneau.echecModele");
      default: {
        const code = reglages?.selected_language;
        if (!code || code === "auto") return t("panneau.pret");
        let langue = code;
        try {
          langue =
            new Intl.DisplayNames([i18n.language], { type: "language" }).of(
              code,
            ) ?? code;
        } catch (e) {
          console.error("fenetres: language name unknown", code, e);
        }
        return t("panneau.pretEn", { langue: langue.toLowerCase() });
      }
    }
  })();
  const touche =
    libelleRaccourci(reglages?.bindings?.transcribe?.current_binding, mac) ??
    t("hud.laTouche");
  const geste =
    reglages?.shortcut_activation === "toggle"
      ? t("panneau.gesteBascule", { touche })
      : t("panneau.gesteMaintien", { touche });
  const actifId = actif ?? modes[0]?.id ?? null;
  const enregistrement = reunions?.recording ?? null;

  return (
    <div
      data-fenetre="panneau"
      role="dialog"
      aria-label={t("panneau.nom")}
      className="surface-taillee flex max-h-screen w-full flex-col gap-large rounded-carte p-large text-corps text-encre-corps"
      style={{ maxWidth: LARGEUR_PANNEAU }}
    >
      {/* Dictation state */}
      <section className="flex flex-col gap-petit">
        <div className="flex items-start gap-petit">
          <span
            aria-hidden
            data-point={repos ?? phase}
            className={cx(
              "mt-[5px] size-2 shrink-0 rounded-full",
              repos === "ready" && "bg-accent-obsidienne",
              repos === "missing" && "bg-encre-eteinte",
              (repos === "loading" || repos === "busy") && "bg-encre-second",
              repos === "failed" && "bg-encre-titre",
              phase === "listening" && "bg-ambre-repli",
              (phase === "transcribing" || phase === "formatting") &&
                "bg-encre-second",
              phase === "error" && "bg-encre-titre",
            )}
          />
          <div className="flex min-w-0 flex-col gap-fin">
            <p className="font-medium text-encre-titre">{message}</p>
            <p className="text-second text-encre-second">{geste}</p>
          </div>
        </div>
        {echec && <Bandeau message={echec} />}
      </section>

      {/* Meeting */}
      {enregistrement ? (
        <Bouton
          className="w-full justify-start py-serre font-medium"
          onClick={() =>
            void lancer(
              "stop_meeting_recording",
              commands.stopMeetingRecording(),
            ).then(() =>
              lancer("close_window", commands.closeWindow("panneau")),
            )
          }
        >
          <Square
            size={12}
            aria-hidden
            className="shrink-0 fill-current text-ambre-repli"
          />
          <span className="flex-1 text-left text-corps">
            {t("panneau.arreter")}
          </span>
          <span className="tabular-nums text-encre-second">
            {horloge(enregistrement.elapsed_secs)}
          </span>
        </Bouton>
      ) : (
        <Bouton
          variante="plein"
          className="w-full text-corps"
          title={t("panneau.enregistrerAide")}
          icone={<CircleDot size={14} aria-hidden />}
          onClick={() =>
            void lancer(
              "start_meeting",
              commands.startMeeting({
                title: null,
                app: null,
                microphone: true,
              }),
            ).then((ok) =>
              ok === undefined
                ? undefined
                : lancer("close_window", commands.closeWindow("panneau")),
            )
          }
        >
          {t("panneau.enregistrer")}
        </Bouton>
      )}

      {/* Active mode */}
      {modes.length > 0 && (
        <section
          className="flex flex-col gap-petit"
          aria-labelledby="panneau-mode"
        >
          <Legende id="panneau-mode">{t("panneau.mode")}</Legende>
          {/* Past four modes the grid scrolls: the window is fixed and the footer must stay in it. */}
          <div className="grid max-h-[124px] grid-cols-2 gap-petit overflow-y-auto">
            {modes.map((m) => {
              const choisi = m.id === actifId;
              return (
                <button
                  key={m.id}
                  type="button"
                  aria-pressed={choisi}
                  onClick={() =>
                    void lancer(
                      "set_active_mode",
                      commands.setActiveMode(m.id),
                    ).then((r) => r === undefined || setActif(m.id))
                  }
                  className={cx(
                    "focus-contour mouvement-doux flex min-w-0 cursor-pointer items-center gap-petit rounded-controle border px-petit py-demi text-left transition-[filter] hover:brightness-125",
                    choisi
                      ? "border-surface-contour bg-surface-selection"
                      : "border-surface-repos bg-surface-onglet",
                  )}
                >
                  <span
                    aria-hidden
                    className="flex size-[18px] shrink-0 items-center justify-center rounded-icone bg-surface-piste text-encre-titre"
                  >
                    <Icone
                      symbole={ICONES_MODES[m.icon ?? ""] ?? "mic"}
                      cote={12}
                    />
                  </span>
                  <span
                    className={cx(
                      "truncate text-second",
                      choisi
                        ? "font-medium text-encre-titre"
                        : "text-encre-corps",
                    )}
                  >
                    {m.name}
                  </span>
                </button>
              );
            })}
          </div>
        </section>
      )}

      {/* Last dictation */}
      {derniere && (
        <section
          className="flex flex-col gap-petit"
          aria-labelledby="panneau-derniere"
        >
          <Legende id="panneau-derniere">{t("panneau.derniere")}</Legende>
          <div className="flex items-start gap-petit rounded-controle bg-surface-repos p-petit">
            <button
              type="button"
              title={t("panneau.ouvrirDictees")}
              onClick={() =>
                void ouvrir({ screen: "dictations", project_id: null })
              }
              className="focus-contour min-w-0 flex-1 cursor-pointer rounded-touche text-left"
            >
              <span className="line-clamp-2 text-second text-encre-corps">
                {aPlat(derniere.text)}
              </span>
            </button>
            <Bouton
              variante="icone"
              aria-label={copie ? t("panneau.copie") : t("panneau.copier")}
              title={t("panneau.copierAide")}
              icone={
                copie ? (
                  <Check size={14} aria-hidden />
                ) : (
                  <Copy size={14} aria-hidden />
                )
              }
              onClick={() =>
                void lancer(
                  "copy_dictation",
                  commands.copyDictation(derniere.id, false),
                ).then((r) => r === undefined || setCopie(true))
              }
            />
          </div>
        </section>
      )}

      {/* Shortcut tile: transcribe a file */}
      <button
        type="button"
        title={t("panneau.fichierAide")}
        aria-label={t("panneau.fichierAide")}
        onClick={() =>
          void ouvrir({ screen: "transcriptions", project_id: null })
        }
        className="focus-contour mouvement-doux flex cursor-pointer flex-col items-center gap-serre rounded-controle border border-arete-controle bg-surface-repos py-petit transition-[filter] hover:brightness-125"
      >
        <FilePlus size={15} aria-hidden className="text-encre-titre" />
        <span className="text-mention text-encre-second">
          {t("panneau.fichier")}
        </span>
      </button>

      {/* Footer */}
      <footer className="flex flex-col gap-moyen">
        <hr className="m-0 h-px border-0 bg-arete-filet" />
        <div className="flex items-center gap-petit">
          <Bouton onClick={() => void ouvrir(null)}>
            {t("panneau.ouvrirMurmur")}
            <Touches libelle={mac ? "⌘0" : "Ctrl+0"} />
          </Bouton>
          <span className="flex-1" />
          <Bouton
            variante="icone"
            aria-label={t("panneau.reglages")}
            title={t("panneau.reglagesAide", {
              raccourci: mac ? "⌘," : "Ctrl+,",
            })}
            icone={<Icone symbole="gearshape" cote={14} />}
            onClick={() =>
              void ouvrir({ screen: "settings", project_id: null })
            }
          />
          <Bouton
            variante="icone"
            aria-label={t("panneau.quitter")}
            title={t("panneau.quitterAide", {
              raccourci: mac ? "⌘Q" : "Ctrl+Q",
            })}
            icone={<Power size={14} aria-hidden />}
            onClick={() => void quitter()}
          />
        </div>
      </footer>
    </div>
  );
};
