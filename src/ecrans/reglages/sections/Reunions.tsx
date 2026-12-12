import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { open } from "@tauri-apps/plugin-dialog";
import { commands, type SummaryTemplate } from "@/bindings";
import { useSettings } from "@/hooks/useSettings";
import {
  Bandeau,
  Bouton,
  Groupe,
  Interrupteur,
  Rangee,
  Selecteur,
  ZoneTexte,
} from "@/ui";
import { Erreur } from "../BandeauErreur";
import { libelleErreur } from "../erreur";
import { useKlythi } from "../useKlythi";

const LIMITE_CONSIGNE = 1000;
const ANCRES = [
  "auto",
  "top_left",
  "top_center",
  "top_right",
  "bottom_left",
  "bottom_center",
  "bottom_right",
] as const;

/** The Mac's "Réunions" section: detection, summary, folder, bar position. */
export const Reunions = () => {
  const { t } = useTranslation("reglages");
  const { settings, refreshSettings } = useSettings();
  const { reglages, erreur, modifier } = useKlythi();
  const [gabarits, setGabarits] = useState<SummaryTemplate[]>([]);
  const [echec, setEchec] = useState<string | null>(null);

  useEffect(() => {
    commands
      .listSummaryTemplates()
      .then((r) => {
        if (r.status === "ok") setGabarits(r.data);
        else setEchec(libelleErreur(t, r.error));
      })
      .catch((e) => {
        console.error("list_summary_templates failed:", e);
        setEchec(libelleErreur(t, String(e)));
      });
  }, [t]);

  if (!reglages || !settings) return <Erreur erreur={erreur} />;
  const reunion = reglages.meeting;
  const gabarit = settings.meeting_template ?? "decisions";
  const dossier = settings.meeting_notes_dir ?? null;

  const ecrire = async (
    appel: Promise<{ status: string; error?: unknown }>,
  ) => {
    try {
      const r = await appel;
      if (r.status === "error") {
        console.error("meeting setting refused:", r.error);
        setEchec(libelleErreur(t, r.error));
      } else setEchec(null);
      await refreshSettings();
    } catch (e) {
      console.error("meeting setting failed:", e);
      setEchec(libelleErreur(t, String(e)));
    }
  };

  const choisirDossier = async () => {
    try {
      const choisi = await open({ directory: true, multiple: false });
      if (typeof choisi === "string")
        await ecrire(commands.changeMeetingNotesDirSetting(choisi));
    } catch (e) {
      console.error("folder picker failed:", e);
      setEchec(t("reunions.dossierEchec"));
    }
  };

  return (
    <>
      <Erreur erreur={erreur} />
      {echec && <Bandeau message={echec} />}
      <Groupe titre={t("reunions.titre")}>
        <Rangee
          libelle={t("reunions.detecter")}
          aide={t("reunions.detecterAide")}
        >
          <Interrupteur
            actif={reunion.detect_calls}
            onChange={(v) =>
              void modifier((s) => {
                s.meeting.detect_calls = v;
              })
            }
          />
        </Rangee>
        <Rangee
          libelle={t("reunions.enchainer")}
          aide={t("reunions.enchainerAide")}
        >
          <Interrupteur
            actif={reunion.process_after_stop}
            onChange={(v) =>
              void modifier((s) => {
                s.meeting.process_after_stop = v;
              })
            }
          />
        </Rangee>
        <Rangee
          libelle={t("reunions.gabarit")}
          aide={t("reunions.gabaritAide")}
        >
          <Selecteur
            valeur={gabarit}
            onChange={(v) =>
              void ecrire(commands.changeMeetingTemplateSetting(v))
            }
            options={
              gabarits.length
                ? gabarits.map((g) => ({ valeur: g.id, libelle: g.name }))
                : [{ valeur: gabarit, libelle: gabarit }]
            }
          />
        </Rangee>
        {gabarit === "perso" && (
          <Rangee libelle={t("reunions.consigne")} libre>
            <ZoneTexte
              rows={3}
              maxLength={LIMITE_CONSIGNE}
              aria-label={t("reunions.consigne")}
              placeholder={t("reunions.consigneExemple")}
              defaultValue={reunion.summary_instructions}
              onBlur={(e) => {
                const valeur = e.target.value;
                if (valeur !== reunion.summary_instructions)
                  void modifier((s) => {
                    s.meeting.summary_instructions = valeur;
                  });
              }}
            />
            <span className="text-second text-encre-second">
              {reunion.summary_instructions.trim()
                ? t("reunions.consigneCompte", {
                    n: reunion.summary_instructions.length,
                    max: LIMITE_CONSIGNE,
                  })
                : t("reunions.consigneVide")}
            </span>
          </Rangee>
        )}
        <Rangee
          libelle={t("reunions.markdown")}
          aide={dossier ?? t("reunions.markdownAide")}
        >
          {dossier && (
            <Bouton
              variante="fantome"
              onClick={() =>
                void ecrire(commands.changeMeetingNotesDirSetting(null))
              }
            >
              {t("reunions.retirer")}
            </Bouton>
          )}
          <Bouton onClick={() => void choisirDossier()}>
            {t("reunions.choisir")}
          </Bouton>
        </Rangee>
        <Rangee
          libelle={t("reunions.position")}
          aide={t("reunions.positionAide")}
        >
          <Selecteur
            valeur={reunion.pastille_anchor}
            onChange={(v) =>
              void modifier((s) => {
                s.meeting.pastille_anchor = v;
              })
            }
            options={ANCRES.map((a) => ({
              valeur: a,
              libelle: t(`reunions.ancres.${a}`),
            }))}
          />
        </Rangee>
      </Groupe>
    </>
  );
};
