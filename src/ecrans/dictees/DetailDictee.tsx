import { MessageSquareText } from "lucide-react";
import { useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { commands, type Dictation, type Mode } from "@/bindings";
import { Bouton, Menu, Roue } from "@/ui";
import { appeler } from "./appel";
import { Feuille } from "./Feuille";
import { mesures } from "./liste";

/**
 * Detail of a dictation (Mac: DetailDictee in VueHistorique.swift): full
 * text, origin, measures, and "Process again with…", which shows another
 * mode's result without touching the history unless asked.
 */
export const DetailDictee = ({
  entree,
  surFermer,
  surSupprimer,
  surRemplace,
  surErreur,
}: {
  entree: Dictation;
  surFermer: () => void;
  surSupprimer: () => void;
  /** The text was replaced in the history: the new entry as Rust kept it. */
  surRemplace: (entree: Dictation) => void;
  surErreur: (message: string) => void;
}) => {
  const { t, i18n } = useTranslation("dictees");
  const idTitre = useId();
  const [modes, setModes] = useState<Mode[]>([]);
  const [enCours, setEnCours] = useState(false);
  const [alerte, setAlerte] = useState<string | null>(null);
  const [retraite, setRetraite] = useState<{
    mode: string;
    texte: string;
  } | null>(null);
  const [remplace, setRemplace] = useState(false);

  useEffect(() => {
    let vivant = true;
    void appeler(commands.listModes()).then((r) => {
      if (!vivant) return;
      // Listed only to offer "Process again": a failure is said, not hidden.
      if (r.ok) setModes(r.data.modes.filter((m) => m.processing !== "raw"));
      else setAlerte(r.message);
    });
    return () => {
      vivant = false;
    };
  }, []);

  const copier = async (brut: boolean) => {
    const r = await appeler(commands.copyDictation(entree.id, brut));
    if (!r.ok) surErreur(r.message);
  };

  const copierTexte = async (texte: string) => {
    try {
      await navigator.clipboard.writeText(texte);
    } catch (e) {
      console.error("clipboard write failed:", e);
      surErreur(e instanceof Error ? e.message : String(e));
    }
  };

  const retraiter = async (mode: Mode) => {
    setEnCours(true);
    setAlerte(null);
    setRemplace(false);
    const r = await appeler(commands.reprocessDictation(entree.id, mode.id));
    setEnCours(false);
    if (r.ok) setRetraite({ mode: mode.name, texte: r.data });
    else {
      setRetraite(null);
      setAlerte(r.message);
    }
  };

  const remplacer = async (texte: string) => {
    const r = await appeler(commands.setDictationText(entree.id, texte));
    if (r.ok) {
      setRemplace(true);
      surRemplace(r.data);
    } else surErreur(r.message);
  };

  const date = new Date(entree.timestamp * 1000);
  const quand = new Intl.DateTimeFormat(i18n.language, {
    dateStyle: "full",
    timeStyle: "short",
  }).format(date);
  const m = mesures(entree.text, entree.audio_ms);
  const parties = [
    t("detail.mots", { count: m.mots }),
    t("detail.caracteres", { count: m.caracteres }),
    ...(m.secondes !== null && m.debit !== null
      ? [
          t("detail.audio", { count: m.secondes }),
          t("detail.debit", { count: m.debit }),
        ]
      : []),
  ];

  return (
    <Feuille idTitre={idTitre} onFermer={surFermer}>
      <div className="flex flex-col gap-moyen">
        <div className="flex items-center gap-moyen">
          <span className="grid size-8 shrink-0 place-items-center rounded-icone bg-surface-repos text-encre-second">
            <MessageSquareText size={16} aria-hidden="true" />
          </span>
          <div className="flex min-w-0 flex-col">
            <h2
              id={idTitre}
              className="text-corps font-medium text-encre-titre"
            >
              {entree.app_name
                ? t("detail.titreApp", { app: entree.app_name })
                : t("detail.titre")}
            </h2>
            <p className="text-second text-encre-second">
              {quand}
              {entree.mode_name &&
                ` · ${t("detail.mode", { mode: entree.mode_name })}`}
            </p>
          </div>
        </div>

        <div className="max-h-[260px] min-h-[80px] overflow-y-auto select-text whitespace-pre-wrap text-corps text-encre-corps">
          {entree.text}
        </div>

        {entree.raw_text && (
          <div className="flex flex-col gap-serre">
            <p className="text-second text-encre-second">{t("detail.brut")}</p>
            <p className="line-clamp-4 select-text whitespace-pre-wrap text-corps text-encre-second">
              {entree.raw_text}
            </p>
          </div>
        )}

        <p className="text-second text-encre-second">{parties.join(", ")}</p>
        {entree.audio_file && (
          <p className="truncate text-second text-encre-second">
            {t("detail.audioGarde", { fichier: entree.audio_file })}
          </p>
        )}

        <div className="flex flex-wrap items-center gap-petit">
          {modes.length > 0 && (
            <Menu
              titre={t("detail.retraiter")}
              elements={modes.map((mode) => ({
                libelle: mode.name,
                action: () => void retraiter(mode),
                desactive: enCours,
              }))}
            />
          )}
          {enCours && <Roue libelle={t("detail.retraitementEnCours")} />}
          {alerte && (
            <p
              role="alert"
              className="line-clamp-2 text-second text-encre-titre"
            >
              {alerte}
            </p>
          )}
        </div>

        {retraite && (
          <div className="flex flex-col gap-serre">
            <div className="flex items-center justify-between gap-petit">
              <p className="text-second text-encre-second">
                {t(
                  remplace ? "detail.modeRetraiteGarde" : "detail.modeRetraite",
                  {
                    mode: retraite.mode,
                  },
                )}
              </p>
              <div className="flex gap-petit">
                <Bouton
                  disabled={remplace}
                  onClick={() => void remplacer(retraite.texte)}
                >
                  {t("detail.remplacer")}
                </Bouton>
                <Bouton onClick={() => void copierTexte(retraite.texte)}>
                  {t("detail.copierCeTexte")}
                </Bouton>
              </div>
            </div>
            <div className="max-h-[160px] min-h-[60px] overflow-y-auto select-text whitespace-pre-wrap text-corps text-encre-corps">
              {retraite.texte}
            </div>
          </div>
        )}

        <div className="flex items-center gap-petit pt-petit">
          <Bouton onClick={surSupprimer}>{t("detail.supprimer")}</Bouton>
          <span className="flex-1" />
          {entree.raw_text && (
            <Bouton
              title={t("detail.copierBrutAide")}
              onClick={() => void copier(true)}
            >
              {t("detail.copierBrut")}
            </Bouton>
          )}
          <Bouton onClick={() => void copier(false)}>
            {t("detail.copier")}
          </Bouton>
          <Bouton variante="plein" onClick={surFermer}>
            {t("detail.fermer")}
          </Bouton>
        </div>
      </div>
    </Feuille>
  );
};
