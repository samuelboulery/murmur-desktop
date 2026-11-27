import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { commands, type TranscribeAcceleratorSetting } from "@/bindings";
import { useSettings } from "@/hooks/useSettings";
import { Groupe, Interrupteur, Rangee, Selecteur } from "@/ui";

interface ChoixAcceleration {
  valeur: string;
  libelle: string;
}

const encoder = (a: TranscribeAcceleratorSetting, gpu: string | null) =>
  a === "cpu" ? "cpu" : a === "gpu" && gpu !== null ? `gpu:${gpu}` : "auto";

/**
 * What Windows needs and the Mac does not have: paste method, the
 * transcription's accelerator, the tray icon. Kept small on purpose.
 */
export const Avance = () => {
  const { t } = useTranslation("reglages");
  const { settings, updateSetting } = useSettings();
  const [choix, setChoix] = useState<ChoixAcceleration[]>([]);

  useEffect(() => {
    commands
      .getAvailableAccelerators()
      .then((a) => {
        const liste: ChoixAcceleration[] = [];
        if (a.transcribe.includes("auto"))
          liste.push({
            valeur: "auto",
            libelle: t("avance.acceleration.auto"),
          });
        if (a.transcribe.includes("gpu"))
          for (const g of a.gpu_devices)
            liste.push({
              valeur: `gpu:${g.id}`,
              libelle: `${g.name} (${Math.round(g.total_vram_mb / 102.4) / 10} Go)`,
            });
        if (a.transcribe.includes("cpu"))
          liste.push({ valeur: "cpu", libelle: t("avance.acceleration.cpu") });
        setChoix(liste);
      })
      .catch((e) => console.error("get_available_accelerators failed:", e));
  }, [t]);

  if (!settings) return null;
  const courant = encoder(
    settings.transcribe_accelerator ?? "auto",
    settings.transcribe_gpu_device ?? null,
  );

  const changerAcceleration = async (valeur: string) => {
    const gpu = valeur.startsWith("gpu:") ? valeur.slice(4) : null;
    const acc: TranscribeAcceleratorSetting =
      gpu !== null ? "gpu" : valeur === "cpu" ? "cpu" : "auto";
    // The device first: "gpu" without one would fall back to automatic.
    await updateSetting("transcribe_gpu_device", gpu);
    await updateSetting("transcribe_accelerator", acc);
  };

  return (
    <Groupe titre={t("avance.titre")} note={t("avance.note")}>
      <Rangee libelle={t("avance.collage")} aide={t("avance.collageAide")}>
        <Selecteur
          largeur={240}
          valeur={settings.paste_method ?? "ctrl_v"}
          onChange={(v) => void updateSetting("paste_method", v)}
          options={(
            ["ctrl_v", "direct", "shift_insert", "ctrl_shift_v"] as const
          ).map((v) => ({
            valeur: v,
            libelle: t(`avance.methodes.${v}`),
          }))}
        />
      </Rangee>
      <Rangee
        libelle={t("avance.acceleration.titre")}
        aide={t("avance.acceleration.aide")}
      >
        <Selecteur
          largeur={240}
          valeur={
            choix.some((c) => c.valeur === courant)
              ? courant
              : (choix[0]?.valeur ?? "auto")
          }
          onChange={(v) => void changerAcceleration(v)}
          options={
            choix.length
              ? choix
              : [{ valeur: "auto", libelle: t("avance.acceleration.auto") }]
          }
        />
      </Rangee>
      <Rangee libelle={t("avance.icone")} aide={t("avance.iconeAide")}>
        <Interrupteur
          actif={settings.show_tray_icon ?? true}
          onChange={(v) => void updateSetting("show_tray_icon", v)}
        />
      </Rangee>
    </Groupe>
  );
};
