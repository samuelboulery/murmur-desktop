import { save } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  commands,
  type ExportFormat,
  type ExportOptions,
  type ProjectDetail,
} from "@/bindings";
import { copyToClipboard } from "@/lib/utils/clipboard";
import { appeler } from "../appel";
import { dossierDe, joindre } from "../logique";

/** The contract's defaults, until the settings answer. */
const DEFAUTS: ExportOptions = {
  timestamps: false,
  end_time: false,
  milliseconds: false,
  chars_per_line: 0,
  multiple_lines: true,
  template: "[{debut}] {texte}",
  favorites_only: false,
  with_words: false,
};

/** Extension a format writes (Mac: `FormatExport.ext`). */
export const extension = (f: ExportFormat) => (f === "perso" ? "txt" : f);

/**
 * Exports, copy and preview of the open project. The layout comes from the
 * settings (`files.export_options`); the editor's "favorites only" view
 * decides the rest. Every failure is a message.
 */
export const useExports = (
  detail: ProjectDetail | null,
  favorisSeuls: boolean,
  surErreur: (m: string) => void,
) => {
  const { t } = useTranslation("transcriptions");
  const [options, setOptions] = useState<ExportOptions>(DEFAUTS);
  const [statut, setStatut] = useState<string | null>(null);
  const [apercu, setApercu] = useState<string | null>(null);

  useEffect(() => {
    let vivant = true;
    void appeler(commands.getMurmurSettings()).then((r) => {
      if (!vivant) return;
      if (r.ok) setOptions(r.data.files.export_options);
      else surErreur(r.message);
    });
    return () => {
      vivant = false;
    };
  }, []);

  const ici = useCallback(
    (avecMots = false): ExportOptions => ({
      ...options,
      favorites_only: favorisSeuls,
      with_words: avecMots,
    }),
    [options, favorisSeuls],
  );

  const exporter = async (format: ExportFormat, avecMots = false) => {
    if (!detail) return;
    const nom = await appeler(
      commands.exportFileName(detail.id, format, avecMots),
    );
    if (!nom.ok) return surErreur(nom.message);
    let chemin: string | null;
    try {
      chemin = await save({
        defaultPath: nom.data,
        filters: [
          {
            name: format === "perso" ? t("export.format.perso") : format,
            extensions: [extension(format)],
          },
        ],
      });
    } catch (e) {
      console.error("save dialog failed:", e);
      return surErreur(e instanceof Error ? e.message : String(e));
    }
    if (!chemin) return;
    const r = await appeler(
      commands.exportProject(detail.id, format, chemin, ici(avecMots)),
    );
    if (r.ok) setStatut(t("export.ecrit", { chemin: r.data }));
    else surErreur(r.message);
  };

  /** Mac: "Écrire à côté du média", in the custom format. */
  const ecrireACote = async () => {
    if (!detail?.source) return;
    const nom = await appeler(
      commands.exportFileName(detail.id, "perso", false),
    );
    if (!nom.ok) return surErreur(nom.message);
    const chemin = joindre(dossierDe(detail.source), nom.data);
    const r = await appeler(
      commands.exportProjectBeside(detail.id, "perso", chemin, ici()),
    );
    if (r.ok) setStatut(t("export.ecrit", { chemin: r.data }));
    else surErreur(r.message);
  };

  const copier = async () => {
    if (!detail) return;
    const r = await appeler(
      commands.exportProjectText(detail.id, "txt", ici()),
    );
    if (!r.ok) return surErreur(r.message);
    if (await copyToClipboard(r.data)) setStatut(t("export.copie"));
    else surErreur(t("export.copieEchec"));
  };

  /** The first ten lines of the custom format, as the Mac previews them. */
  const apercuPerso = async () => {
    if (!detail) return;
    const r = await appeler(
      commands.exportProjectText(detail.id, "perso", ici()),
    );
    if (!r.ok) return surErreur(r.message);
    const lignes = r.data.split("\n");
    setApercu(
      r.data.trim() === ""
        ? t("export.rienAExporter")
        : lignes.slice(0, 10).join("\n") + (lignes.length > 10 ? "\n…" : ""),
    );
  };

  return {
    statut,
    setStatut,
    apercu,
    fermerApercu: () => setApercu(null),
    exporter,
    ecrireACote,
    copier,
    apercuPerso,
  };
};
