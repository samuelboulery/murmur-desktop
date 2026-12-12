import { useTranslation } from "react-i18next";
import { open } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import { useSettings } from "@/hooks/useSettings";
import { useModelStore } from "@/stores/modelStore";
import {
  Bandeau,
  Bouton,
  ChampTexte,
  Groupe,
  Interrupteur,
  Rangee,
  Selecteur,
} from "@/ui";
import type { ExportFormat } from "@/bindings";
import { ChampNombre, usePlage } from "../controles";
import { Erreur } from "../BandeauErreur";
import { useKlythi } from "../useKlythi";

const FORMATS: ExportFormat[] = [
  "txt",
  "md",
  "srt",
  "vtt",
  "docx",
  "json",
  "csv",
  "html",
];
const BORNES_CARACTERES: [number, number] = [0, 200];

/** The Mac's "Fichiers" section: language, export layout, end of a transcription. */
export const Fichiers = () => {
  const { t, i18n } = useTranslation("reglages");
  const plage = usePlage();
  const { settings } = useSettings();
  const modeles = useModelStore((s) => s.models);
  const { reglages, erreur, modifier } = useKlythi();
  const [echec, setEchec] = useState<string | null>(null);
  if (!reglages) return <Erreur erreur={erreur} />;
  const fichiers = reglages.files;
  const options = fichiers.export_options;

  const modele = modeles.find((m) => m.id === settings?.selected_model);
  const noms = new Intl.DisplayNames([i18n.language], { type: "language" });
  const langues = [
    ...new Set([
      ...(fichiers.language ? [fichiers.language] : []),
      ...(modele?.supported_languages ?? []),
    ]),
  ];

  const choisirDossier = async () => {
    try {
      const dossier = await open({ directory: true, multiple: false });
      if (typeof dossier === "string")
        void modifier((s) => {
          s.files.auto_export_dir = dossier;
        });
    } catch (e) {
      console.error("folder picker failed:", e);
      setEchec(t("fichiers.fin.dossierEchec"));
    }
  };

  const regler = (changer: (o: typeof options) => void) =>
    void modifier((s) => changer(s.files.export_options));

  return (
    <>
      <Erreur erreur={erreur} />
      <Groupe
        titre={t("fichiers.transcription.titre")}
        note={t("fichiers.transcription.note")}
      >
        <Rangee libelle={t("fichiers.transcription.langue")}>
          <Selecteur
            valeur={fichiers.language ?? ""}
            onChange={(v) =>
              void modifier((s) => {
                s.files.language = v || null;
              })
            }
            options={[
              { valeur: "", libelle: t("fichiers.transcription.dictee") },
              ...langues.map((l) => ({
                valeur: l,
                libelle: noms.of(l) ?? l,
              })),
            ]}
          />
        </Rangee>
      </Groupe>

      <Groupe titre={t("fichiers.export.titre")}>
        <Rangee
          libelle={t("fichiers.export.horodatage")}
          aide={t("fichiers.export.horodatageAide")}
        >
          <Interrupteur
            actif={options.timestamps}
            onChange={(v) => regler((o) => (o.timestamps = v))}
          />
        </Rangee>
        <Rangee libelle={t("fichiers.export.fin")}>
          <Interrupteur
            actif={options.end_time}
            onChange={(v) => regler((o) => (o.end_time = v))}
          />
        </Rangee>
        <Rangee libelle={t("fichiers.export.millisecondes")}>
          <Interrupteur
            actif={options.milliseconds}
            onChange={(v) => regler((o) => (o.milliseconds = v))}
          />
        </Rangee>
        <Rangee
          libelle={t("fichiers.export.caracteres")}
          aide={`${t("fichiers.export.caracteresAide")} ${plage(...BORNES_CARACTERES)}`}
        >
          <ChampNombre
            nom={t("fichiers.export.caracteres")}
            valeur={options.chars_per_line}
            bornes={BORNES_CARACTERES}
            onChange={(v) => regler((o) => (o.chars_per_line = v))}
          />
        </Rangee>
        <Rangee libelle={t("fichiers.export.lignes")}>
          <Interrupteur
            actif={options.multiple_lines}
            onChange={(v) => regler((o) => (o.multiple_lines = v))}
          />
        </Rangee>
        <Rangee
          libelle={t("fichiers.export.format")}
          aide={t("fichiers.export.formatAide")}
          libre
        >
          <ChampTexte
            aria-label={t("fichiers.export.format")}
            className="w-full"
            value={options.template}
            onChange={(e) => regler((o) => (o.template = e.target.value))}
          />
        </Rangee>
      </Groupe>

      <Groupe titre={t("fichiers.fin.titre")}>
        <Rangee
          libelle={t("fichiers.fin.nettoyer")}
          aide={t("fichiers.fin.nettoyerAide")}
        >
          <Interrupteur
            actif={fichiers.auto_cleanup}
            onChange={(v) =>
              void modifier((s) => {
                s.files.auto_cleanup = v;
              })
            }
          />
        </Rangee>
        <Rangee libelle={t("fichiers.fin.exporter")}>
          <Interrupteur
            actif={fichiers.auto_export}
            onChange={(v) =>
              void modifier((s) => {
                s.files.auto_export = v;
              })
            }
          />
        </Rangee>
        {fichiers.auto_export && (
          <>
            <Rangee
              libelle={t("fichiers.fin.dossier")}
              aide={fichiers.auto_export_dir ?? t("fichiers.fin.aCote")}
            >
              {fichiers.auto_export_dir && (
                <Bouton
                  variante="fantome"
                  onClick={() =>
                    void modifier((s) => {
                      s.files.auto_export_dir = null;
                    })
                  }
                >
                  {t("fichiers.fin.retirer")}
                </Bouton>
              )}
              <Bouton onClick={() => void choisirDossier()}>
                {t("fichiers.fin.choisir")}
              </Bouton>
            </Rangee>
            {FORMATS.map((f) => (
              <Rangee key={f} libelle={t(`fichiers.formats.${f}`)}>
                <Interrupteur
                  actif={fichiers.auto_export_formats.includes(f)}
                  onChange={(v) =>
                    void modifier((s) => {
                      const sans = s.files.auto_export_formats.filter(
                        (x) => x !== f,
                      );
                      s.files.auto_export_formats = v ? [...sans, f] : sans;
                    })
                  }
                />
              </Rangee>
            ))}
          </>
        )}
      </Groupe>
      {echec && <Bandeau message={echec} />}
    </>
  );
};
