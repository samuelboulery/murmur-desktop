// Meeting carnet, the `carnet` window (Mac: Carnet.swift, VueCarnet): notes
// typed during the recording, each kept at its moment, and the markers. As on
// the Mac a line is neither edited nor deleted. The live transcript of the Mac
// is out of scope: only the notes are shown.
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import {
  commands,
  events,
  type ApiError,
  type KlythiSettings,
  type NotebookLine,
} from "@/bindings";
import { Bandeau, Icone, Touches } from "@/ui";
import { BoutonPastille } from "../BoutonPastille";
import { Poignee } from "../pastille/Pastille";
import { estMac, executer, phraseEchec, useEvenement } from "../commun";
import { horloge, libelleRaccourci, trierCarnet } from "../regles";

export const Carnet = () => {
  const { t } = useTranslation("fenetres");
  const [lignes, setLignes] = useState<NotebookLine[]>([]);
  const [klythi, setKlythi] = useState<KlythiSettings | null>(null);
  const [saisie, setSaisie] = useState("");
  const [envoi, setEnvoi] = useState(false);
  const [echec, setEchec] = useState<string | null>(null);
  const champ = useRef<HTMLInputElement>(null);
  const fin = useRef<HTMLLIElement>(null);
  const mac = estMac();

  const surEchec = (e: ApiError | string) => setEchec(phraseEchec(t, e));

  useEffect(() => {
    executer(
      "get_meeting_notebook",
      commands.getMeetingNotebook(),
      surEchec,
    ).then((l) => l && setLignes(trierCarnet(l)));
    executer(
      "get_klythi_settings",
      commands.getKlythiSettings(),
      surEchec,
    ).then((m) => m && setKlythi(m));
    // The carnet takes the keyboard when it opens (Carnet.swift, onAppear).
    champ.current?.focus();
    const reprendre = () => champ.current?.focus();
    window.addEventListener("focus", reprendre);
    return () => window.removeEventListener("focus", reprendre);
    // Read once at mount; events keep it current.
  }, []);

  useEvenement(events.notebookChanged, (n) => setLignes(trierCarnet(n.lines)));
  useEvenement(events.klythiSettingsChanged, (m) => setKlythi(m.settings));

  // The last line stays in sight; each new note or marker scrolls back to it.
  useEffect(() => {
    fin.current?.scrollIntoView?.({ block: "end" });
  }, [lignes.length]);

  const raccourci =
    libelleRaccourci(klythi?.meeting.notebook_shortcut, mac) ??
    (mac ? "⌥N" : "Alt+N");

  const fermer = () =>
    executer("close_window", commands.closeWindow("carnet"), surEchec);

  const noter = async () => {
    const texte = saisie.trim();
    if (!texte || envoi) return;
    setEnvoi(true);
    setEchec(null);
    const ligne = await executer(
      "add_meeting_note",
      commands.addMeetingNote(texte),
      surEchec,
    );
    setEnvoi(false);
    // The text stays in the field when the note was refused: nothing is lost.
    if (ligne) {
      setSaisie("");
      setLignes((avant) =>
        avant.some((l) => l.id === ligne.id)
          ? avant
          : trierCarnet([...avant, ligne]),
      );
    }
  };

  const touche = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter" && !e.nativeEvent.isComposing) {
      e.preventDefault();
      void noter();
    }
  };

  return (
    <div
      data-fenetre="carnet"
      role="region"
      aria-label={t("carnet.nom")}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.preventDefault();
          void fermer();
        }
      }}
      className="surface-taillee flex h-screen w-screen flex-col overflow-hidden rounded-carte text-encre-corps"
    >
      <header
        data-tauri-drag-region
        className="flex h-10 shrink-0 items-center gap-petit border-b border-arete-filet pl-petit pr-[7px]"
      >
        <Poignee aide={t("carnet.glisser")} />
        <h1
          data-tauri-drag-region
          className="text-second font-semibold text-encre-titre"
        >
          {t("carnet.titre")}
        </h1>
        <span data-tauri-drag-region className="flex-1" />
        <Touches libelle={raccourci} />
        <BoutonPastille
          symbole="xmark"
          titre={t("carnet.fermer")}
          aide={t("carnet.fermerAide", { raccourci })}
          onClick={() => void fermer()}
        />
      </header>
      <div className="flex min-h-0 flex-1 flex-col px-large pt-moyen">
        {lignes.length === 0 && (
          <p className="text-second text-encre-second">{t("carnet.invite")}</p>
        )}
        <ol
          aria-label={t("carnet.lignes")}
          className="flex min-h-0 flex-1 flex-col gap-demi overflow-y-auto"
        >
          {lignes.map((ligne) => (
            <li
              key={ligne.id}
              data-ligne={ligne.text === null ? "repere" : "note"}
              className="flex items-baseline gap-petit"
            >
              <span className="min-w-10 text-mention tabular-nums text-encre-faible">
                {horloge(ligne.position_ms / 1000)}
              </span>
              {ligne.text === null ? (
                <span className="flex items-center gap-serre self-center text-mention text-ambre-repli">
                  <Icone symbole="flag" cote={12} />
                  {t("carnet.repere")}
                </span>
              ) : (
                <span className="line-clamp-2 select-text text-second">
                  {ligne.text}
                </span>
              )}
            </li>
          ))}
          <li ref={fin} aria-hidden className="h-0" />
        </ol>
      </div>
      {echec && (
        <div className="px-large pt-petit">
          <Bandeau message={echec} />
        </div>
      )}
      <div className="px-large pb-large pt-petit">
        <input
          ref={champ}
          value={saisie}
          onChange={(e) => setSaisie(e.target.value)}
          onKeyDown={touche}
          aria-label={t("carnet.note")}
          placeholder={t("carnet.noteInvite")}
          className="focus-contour h-controle w-full rounded-controle bg-surface-repos px-petit text-second text-encre-corps placeholder:text-encre-faible"
        />
      </div>
    </div>
  );
};
