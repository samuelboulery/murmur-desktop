// Meeting pastille, the `pastille` window (Mac: Pastille.swift, VuePastille):
// a 34 px capsule floating in a 560 by 42 window, from the call proposal to the
// report. Everything it says comes from `PastilleState`.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Check } from "lucide-react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  commands,
  events,
  type ApiError,
  type KlythiSettings,
  type PastilleState,
} from "@/bindings";
import { Icone, cx } from "@/ui";
import { BoutonPastille } from "../BoutonPastille";
import {
  estMac,
  executer,
  phraseEchec,
  useEvenement,
  type Resultat,
} from "../commun";
import {
  alignementPastille,
  horloge,
  libelleRaccourci,
  pourcentPreparation,
} from "../regles";

/** Height of the capsule (Pastille.swift, VuePastille.hauteur). */
const HAUTEUR = 34;
/** Tracks of a meeting, as Rust labels them (VueEnregistrement.swift, etiquetteMicro, etiquetteSysteme). */
const MOI = "Moi";
const AUTRES = "Autres";
const PROFIL = [0.6, 1, 0.78];

const Point = ({ ton }: { ton: "ambre" | "faible" | "accent" }) => (
  <span
    aria-hidden
    className={cx(
      "size-2 shrink-0 rounded-full",
      ton === "ambre" && "bg-ambre-repli",
      ton === "faible" && "bg-encre-faible",
      ton === "accent" && "bg-accent-obsidienne",
    )}
  />
);

const Filet = ({ large = false }: { large?: boolean }) => (
  <span
    aria-hidden
    className={cx("h-4 w-px shrink-0 bg-arete-controle", large && "mx-[3px]")}
  />
);

/** Three bars for a track's level: off without sound, amber with (Pastille.swift, Niveau). */
const Niveau = ({ nom, valeur }: { nom: string; valeur: number }) => {
  const { t } = useTranslation("fenetres");
  const v = Math.min(Math.max(valeur, 0), 1);
  return (
    <span
      role="meter"
      aria-label={t("pastille.niveau", { nom })}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(v * 100)}
      aria-valuetext={
        v > 0 ? `${Math.round(v * 100)} %` : t("pastille.aucunSon")
      }
      className="flex items-center gap-serre"
    >
      <span className="text-mention text-encre-second">{nom}</span>
      <span className="flex h-3 items-end gap-[1.5px]">
        {PROFIL.map((p, i) => (
          <span
            key={i}
            className={cx(
              "mouvement-jauge w-fin rounded-[1px] transition-[height]",
              v > 0 ? "bg-ambre-repli" : "bg-encre-eteinte",
            )}
            style={{ height: 3 + 9 * v * p }}
          />
        ))}
      </span>
    </span>
  );
};

/** The six dots of a panel that drags, on the left (Pastille.swift, Poignee). */
export const Poignee = ({ aide }: { aide: string }) => (
  <span
    data-tauri-drag-region
    title={aide}
    aria-hidden
    className="grid h-[26px] w-[14px] shrink-0 cursor-grab grid-cols-2 content-center justify-center gap-[2.5px]"
  >
    {Array.from({ length: 6 }, (_, i) => (
      <span
        key={i}
        data-tauri-drag-region
        className="size-[2.5px] rounded-full bg-encre-faible"
      />
    ))}
  </span>
);

export const Pastille = () => {
  const { t } = useTranslation("fenetres");
  const [etat, setEtat] = useState<PastilleState | null>(null);
  const [klythi, setKlythi] = useState<KlythiSettings | null>(null);
  const [echec, setEchec] = useState<string | null>(null);
  const glisse = useRef(false);
  const mac = estMac();

  const surEchec = (e: ApiError | string) => setEchec(phraseEchec(t, e));

  useEffect(() => {
    executer("get_pastille_state", commands.getPastilleState(), surEchec).then(
      (e) => e && setEtat(e),
    );
    executer(
      "get_klythi_settings",
      commands.getKlythiSettings(),
      surEchec,
    ).then((m) => m && setKlythi(m));
    // Let go after a drag: the window snaps to the nearest anchor, kept for
    // the next meetings (Pastille.swift, glisser). Only a move that follows a
    // press on the drag region counts, not Rust placing the window.
    let attente: ReturnType<typeof setTimeout> | undefined;
    let retirer: (() => void) | undefined;
    let fini = false;
    getCurrentWindow()
      .onMoved(() => {
        if (!glisse.current) return;
        clearTimeout(attente);
        attente = setTimeout(() => {
          glisse.current = false;
          executer(
            "pastille_drag_ended",
            commands.pastilleDragEnded(),
            surEchec,
          );
        }, 250);
      })
      .then((r) => (fini ? r() : (retirer = r)))
      .catch((e: unknown) =>
        console.error("fenetres: pastille move listener failed", e),
      );
    return () => {
      fini = true;
      clearTimeout(attente);
      retirer?.();
    };
    // Read once at mount; events keep it current.
  }, []);

  useEvenement(events.pastilleState, (e) => {
    setEtat((avant) => {
      if (avant?.shape.shape !== e.shape.shape) setEchec(null);
      return e;
    });
  });
  useEvenement(events.klythiSettingsChanged, (m) => setKlythi(m.settings));

  if (!etat || etat.shape.shape === "hidden") {
    return echec ? <Coque alignement="centre">{erreur()}</Coque> : null;
  }

  const forme = etat.shape;
  const enregistrement = [
    "recording",
    "starting",
    "paused",
    "marker",
    "silent",
  ].includes(forme.shape);
  const repliee =
    etat.collapsed && ["recording", "paused", "marker"].includes(forme.shape);
  const enPause = forme.shape === "paused";
  const repere =
    libelleRaccourci(klythi?.meeting.marker_shortcut, mac) ??
    (mac ? "⌥M" : "Alt+M");
  const carnet =
    libelleRaccourci(klythi?.meeting.notebook_shortcut, mac) ??
    (mac ? "⌥N" : "Alt+N");

  const faire = (nom: string, appel: Promise<Resultat<unknown>>) => {
    setEchec(null);
    void executer(nom, appel, surEchec);
  };
  const arreter = () =>
    faire("stop_meeting_recording", commands.stopMeetingRecording());

  function erreur() {
    return (
      <>
        <Icone symbole="exclamationmark.triangle" cote={11} />
        <span
          className="max-w-[300px] truncate text-encre-titre"
          title={echec ?? ""}
        >
          {echec}
        </span>
        <BoutonPastille
          symbole="xmark"
          titre={t("pastille.fermerAlerte")}
          onClick={() => setEchec(null)}
        />
      </>
    );
  }

  const horlogeVue = (ton: "ambre" | "second") => (
    <span
      aria-label={t("pastille.duree")}
      className={cx(
        "text-second font-semibold tabular-nums",
        ton === "ambre" ? "text-ambre-repli" : "text-encre-second",
      )}
    >
      {horloge(etat.elapsed_secs)}
    </span>
  );

  const gauche = (): ReactNode => {
    switch (forme.shape) {
      case "proposed":
        return (
          <>
            <Point ton="accent" />
            <span className="max-w-[220px] truncate text-encre-titre">
              {t("pastille.utiliseLeMicro", { nom: forme.app.name })}
            </span>
            <BoutonPastille
              titre={t("pastille.enregistrer")}
              principal
              onClick={() =>
                faire(
                  "answer_meeting_proposal",
                  commands.answerMeetingProposal("record"),
                )
              }
            />
            <BoutonPastille
              titre={t("pastille.toujours")}
              aide={t("pastille.toujoursAide")}
              onClick={() =>
                faire(
                  "answer_meeting_proposal",
                  commands.answerMeetingProposal("always_for_app"),
                )
              }
            />
            <BoutonPastille
              titre={t("pastille.jamais")}
              aide={t("pastille.jamaisAide")}
              onClick={() =>
                faire(
                  "answer_meeting_proposal",
                  commands.answerMeetingProposal("never_for_app"),
                )
              }
            />
            <BoutonPastille
              symbole="xmark"
              titre={t("pastille.ignorer")}
              onClick={() =>
                faire(
                  "answer_meeting_proposal",
                  commands.answerMeetingProposal("ignore"),
                )
              }
            />
          </>
        );
      case "starting":
        return (
          <>
            <Point ton="ambre" />
            {horlogeVue("ambre")}
            <Filet />
            <span className="text-encre-titre">{t("pastille.prevenez")}</span>
          </>
        );
      case "ending":
        return (
          <>
            <Point ton="ambre" />
            {horlogeVue("ambre")}
            <Filet />
            <span className="max-w-[190px] truncate text-encre-titre">
              {t("pastille.aLacheLeMicro", { nom: forme.app_name })}
            </span>
            <span className="shrink-0 tabular-nums text-ambre-repli">
              {t("pastille.arretDans", { secondes: forme.seconds_left })}
            </span>
            <BoutonPastille
              titre={t("pastille.continuer")}
              principal
              onClick={() =>
                faire(
                  "continue_meeting_recording",
                  commands.continueMeetingRecording(),
                )
              }
            />
            <BoutonPastille
              symbole="stop"
              titre={t("pastille.arreter")}
              onClick={arreter}
            />
          </>
        );
      case "recording":
        return (
          <>
            <Point ton="ambre" />
            {horlogeVue("ambre")}
            <Filet />
            {etat.mic_level !== null && (
              <Niveau nom={MOI} valeur={etat.mic_level} />
            )}
            <Niveau nom={AUTRES} valeur={etat.others_level} />
          </>
        );
      case "paused":
        return (
          <>
            <Point ton="faible" />
            <span className="text-encre-second">{t("pastille.enPause")}</span>
            {horlogeVue("second")}
          </>
        );
      case "marker":
        return (
          <>
            <Point ton="ambre" />
            {horlogeVue("ambre")}
            <Filet />
            <span className="flex text-ambre-repli" aria-hidden>
              <Icone symbole="flag" cote={12} />
            </span>
            <span>{t("pastille.repereA", { position: forme.position })}</span>
          </>
        );
      case "silent":
        return (
          <>
            <Point ton="ambre" />
            <span className="flex text-encre-titre" aria-hidden>
              <Icone symbole="exclamationmark.triangle" cote={11} />
            </span>
            <span className="text-encre-titre">
              {t("pastille.aucunSonRecu", { piste: forme.track })}
            </span>
            {horlogeVue("ambre")}
          </>
        );
      case "preparing": {
        const pourcent = pourcentPreparation(forme.step);
        return (
          <>
            <span className="flex text-accent-obsidienne" aria-hidden>
              <Icone symbole="ellipsis.circle" cote={14} />
            </span>
            <span className="pr-demi tabular-nums">
              {pourcent === null
                ? t("pastille.compteRendu")
                : t("pastille.transcription", { pourcent })}
            </span>
          </>
        );
      }
      case "ready":
        return (
          <>
            <Check
              size={10}
              strokeWidth={3.5}
              aria-hidden
              className="shrink-0 text-accent-obsidienne"
            />
            <span className="max-w-[240px] truncate font-semibold text-encre-titre">
              {forme.title}
            </span>
            <BoutonPastille
              titre={t("pastille.ouvrir")}
              principal
              onClick={() =>
                faire(
                  "open_main_window",
                  commands.openMainWindow({
                    screen: "meetings",
                    project_id: forme.meeting_id,
                  }),
                )
              }
            />
            <BoutonPastille
              symbole="xmark"
              titre={t("pastille.plusTard")}
              aide={t("pastille.plusTardAide")}
              onClick={() =>
                faire("dismiss_pastille", commands.dismissPastille())
              }
            />
          </>
        );
      case "to_transcribe":
        return (
          <>
            <Point ton="faible" />
            <span>{t("pastille.enregistrementFini")}</span>
            <BoutonPastille
              titre={t("pastille.transcrire")}
              principal
              onClick={() =>
                faire(
                  "process_meeting_job",
                  commands.processMeetingJob(forme.job_id),
                )
              }
            />
            <BoutonPastille
              symbole="xmark"
              titre={t("pastille.plusTard")}
              aide={t("pastille.plusTardAide")}
              onClick={() =>
                faire("dismiss_pastille", commands.dismissPastille())
              }
            />
          </>
        );
      case "failed":
        return (
          <>
            <span className="flex text-encre-titre" aria-hidden>
              <Icone symbole="exclamationmark.triangle" cote={11} />
            </span>
            <span
              className="max-w-[300px] truncate text-encre-titre"
              title={forme.message}
            >
              {forme.message}
            </span>
            {forme.openable && (
              <BoutonPastille
                titre={t("pastille.ouvrir")}
                onClick={() =>
                  faire(
                    "open_main_window",
                    commands.openMainWindow({
                      screen: "meetings",
                      project_id: null,
                    }),
                  )
                }
              />
            )}
            <BoutonPastille
              symbole="xmark"
              titre={t("pastille.ranger")}
              onClick={() =>
                faire("dismiss_pastille", commands.dismissPastille())
              }
            />
          </>
        );
    }
  };

  const commandesVue = (
    <span className="flex items-center gap-serre">
      <BoutonPastille
        symbole="flag"
        titre={t("pastille.poserRepere")}
        aide={t("pastille.poserRepereAide", { raccourci: repere })}
        disabled={enPause}
        onClick={() => faire("add_meeting_marker", commands.addMeetingMarker())}
      />
      <BoutonPastille
        symbole="note.text"
        titre={t(
          etat.notebook_open
            ? "pastille.fermerCarnet"
            : "pastille.ouvrirCarnet",
        )}
        aide={t(
          etat.notebook_open
            ? "pastille.fermerCarnetAide"
            : "pastille.ouvrirCarnetAide",
          { raccourci: carnet },
        )}
        onClick={() =>
          etat.notebook_open
            ? faire("close_window", commands.closeWindow("carnet"))
            : faire("open_window", commands.openWindow("carnet"))
        }
      />
      {enPause ? (
        <BoutonPastille
          symbole="play"
          titre={t("pastille.reprendre")}
          onClick={() =>
            faire("resume_meeting_recording", commands.resumeMeetingRecording())
          }
        />
      ) : (
        <BoutonPastille
          symbole="pause"
          titre={t("pastille.pause")}
          onClick={() =>
            faire("pause_meeting_recording", commands.pauseMeetingRecording())
          }
        />
      )}
      {/* Stop is final: a hairline keeps it away from Pause. */}
      <Filet large />
      <BoutonPastille
        symbole="stop"
        titre={t("pastille.arreter")}
        onClick={arreter}
      />
    </span>
  );

  const replier = (replie: boolean) =>
    faire("set_pastille_collapsed", commands.setPastilleCollapsed(replie));

  return (
    <Coque
      alignement={alignementPastille(klythi?.meeting.pastille_anchor)}
      forme={forme.shape}
      surDoubleClic={() => enregistrement && replier(!etat.collapsed)}
      surAppui={() => (glisse.current = true)}
      libelle={t("pastille.nom")}
    >
      <Poignee aide={t("pastille.glisser")} />
      {echec ? (
        erreur()
      ) : repliee ? (
        <>
          <Point ton={enPause ? "faible" : "ambre"} />
          {enPause && (
            <span className="text-encre-second">{t("pastille.enPause")}</span>
          )}
          {horlogeVue(enPause ? "second" : "ambre")}
          <BoutonPastille
            symbole="chevron.right"
            titre={t("pastille.deplier")}
            onClick={() => replier(false)}
          />
        </>
      ) : (
        <>
          {gauche()}
          {enregistrement && (
            <>
              <Filet />
              {commandesVue}
            </>
          )}
        </>
      )}
    </Coque>
  );
};

/** The 560 by 42 transparent window and the capsule against its anchor's side. */
const Coque = ({
  alignement,
  forme,
  surDoubleClic,
  surAppui,
  libelle,
  children,
}: {
  alignement: "debut" | "centre" | "fin";
  forme?: string;
  surDoubleClic?: () => void;
  surAppui?: () => void;
  libelle?: string;
  children: ReactNode;
}) => (
  <div
    className={cx(
      "flex h-screen w-screen items-center",
      alignement === "debut" && "justify-start",
      alignement === "centre" && "justify-center",
      alignement === "fin" && "justify-end",
    )}
  >
    <div
      data-fenetre="pastille"
      data-forme={forme}
      data-tauri-drag-region
      role="group"
      aria-label={libelle}
      onDoubleClick={(e) => {
        if (
          e.target === e.currentTarget ||
          (e.target as HTMLElement).dataset.tauriDragRegion !== undefined
        ) {
          surDoubleClic?.();
        }
      }}
      onMouseDown={(e) => {
        if ((e.target as HTMLElement).closest("button")) return;
        surAppui?.();
      }}
      className="surface-taillee mouvement-doux flex shrink-0 select-none items-center gap-petit whitespace-nowrap rounded-full px-[7px] text-second text-encre-corps transition-[width]"
      style={{ height: HAUTEUR }}
    >
      {children}
    </div>
  </div>
);
