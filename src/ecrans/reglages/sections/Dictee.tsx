import { useState } from "react";
import { useTranslation } from "react-i18next";
import { commands } from "@/bindings";
import { useSettings } from "@/hooks/useSettings";
import { useModelStore } from "@/stores/modelStore";
import { Bandeau, Bouton, Groupe, Interrupteur, Rangee, Selecteur } from "@/ui";

const PAR_DEFAUT = "default";

/** The Mac's "Dictée" section: language, during dictation, microphone, window, audio, login, permissions. */
export const Dictee = () => {
  const { t, i18n } = useTranslation("reglages");
  const { settings, updateSetting, audioDevices, outputDevices } =
    useSettings();
  const modeles = useModelStore((s) => s.models);
  const [permission, setPermission] = useState<string | null>(null);
  if (!settings) return null;

  const modele = modeles.find((m) => m.id === settings.selected_model);
  const noms = new Intl.DisplayNames([i18n.language], { type: "language" });
  const nomLangue = (code: string) => {
    try {
      const nom = noms.of(code);
      return nom ? nom.charAt(0).toUpperCase() + nom.slice(1) : code;
    } catch {
      return code;
    }
  };
  const langues = [
    ...new Set([
      settings.selected_language ?? "auto",
      ...(modele?.supports_language_selection ? ["auto"] : []),
      ...(modele?.supported_languages ?? []),
    ]),
  ];
  const micro = settings.selected_microphone ?? PAR_DEFAUT;
  const sortie = settings.selected_output_device ?? PAR_DEFAUT;
  const peripheriques = (liste: typeof audioDevices, courant: string) => [
    { valeur: PAR_DEFAUT, libelle: t("dictee.micro.parDefaut") },
    ...liste
      .filter((d) => d.index !== PAR_DEFAUT)
      .map((d) => ({ valeur: d.name, libelle: d.name })),
    ...(courant !== PAR_DEFAUT &&
    courant !== "Default" &&
    !liste.some((d) => d.name === courant)
      ? [{ valeur: courant, libelle: t("dictee.micro.debranche") }]
      : []),
  ];
  const conserve = settings.recording_retention_period ?? "never";

  const verifierPermissions = async () => {
    try {
      const etat = await commands.getWindowsMicrophonePermissionStatus();
      if (!etat.supported || etat.overall_access !== "denied") {
        setPermission(t("dictee.permissions.accordee"));
        return;
      }
      setPermission(t("dictee.permissions.refusee"));
      const r = await commands.openMicrophonePrivacySettings();
      if (r.status === "error") setPermission(r.error);
    } catch (e) {
      console.error("microphone permission check failed:", e);
      setPermission(t("dictee.permissions.echec"));
    }
  };

  return (
    <>
      <Groupe titre={t("dictee.langue.titre")}>
        <Rangee libelle={t("dictee.langue.langue")}>
          <Selecteur
            valeur={settings.selected_language ?? "fr"}
            onChange={(v) => void updateSetting("selected_language", v)}
            options={langues.map((l) => ({
              valeur: l,
              libelle: l === "auto" ? t("dictee.langue.auto") : nomLangue(l),
            }))}
          />
        </Rangee>
      </Groupe>

      <Groupe titre={t("dictee.pendant.titre")}>
        <Rangee
          libelle={t("dictee.pendant.hesitations")}
          aide={t("dictee.pendant.hesitationsAide")}
        >
          <Interrupteur
            actif={settings.filler_word_removal_enabled ?? false}
            onChange={(v) =>
              void updateSetting("filler_word_removal_enabled", v)
            }
          />
        </Rangee>
        <Rangee libelle={t("dictee.pendant.sons")}>
          <Interrupteur
            actif={settings.audio_feedback ?? false}
            onChange={(v) => void updateSetting("audio_feedback", v)}
          />
        </Rangee>
        <Rangee
          libelle={t("dictee.pendant.couperSon")}
          aide={t("dictee.pendant.couperSonAide")}
        >
          <Interrupteur
            actif={settings.mute_while_recording ?? false}
            onChange={(v) => void updateSetting("mute_while_recording", v)}
          />
        </Rangee>
      </Groupe>

      <Groupe titre={t("dictee.micro.titre")}>
        <Rangee
          libelle={t("dictee.micro.micro")}
          aide={
            micro === PAR_DEFAUT || micro === "Default"
              ? t("dictee.micro.aideParDefaut")
              : t("dictee.micro.aideChoisi")
          }
        >
          <Selecteur
            largeur={260}
            valeur={micro === "Default" ? PAR_DEFAUT : micro}
            onChange={(v) => void updateSetting("selected_microphone", v)}
            options={peripheriques(audioDevices, micro)}
          />
        </Rangee>
        <Rangee
          libelle={t("dictee.micro.sortie")}
          aide={t("dictee.micro.sortieAide")}
        >
          <Selecteur
            largeur={260}
            valeur={sortie === "Default" ? PAR_DEFAUT : sortie}
            onChange={(v) => void updateSetting("selected_output_device", v)}
            options={peripheriques(outputDevices, sortie)}
          />
        </Rangee>
      </Groupe>

      <Groupe titre={t("dictee.fenetre.titre")}>
        <Rangee
          libelle={t("dictee.fenetre.fenetre")}
          aide={t("dictee.fenetre.fenetreAide")}
        >
          <Selecteur
            valeur={settings.overlay_style ?? "minimal"}
            onChange={(v) => void updateSetting("overlay_style", v)}
            options={(["live", "minimal", "none"] as const).map((v) => ({
              valeur: v,
              libelle: t(`dictee.fenetre.styles.${v}`),
            }))}
          />
        </Rangee>
        <Rangee
          libelle={t("dictee.fenetre.position")}
          aide={t("dictee.fenetre.positionAide")}
          desactive={(settings.overlay_style ?? "minimal") === "none"}
        >
          <Selecteur
            valeur={settings.overlay_position ?? "bottom"}
            disabled={(settings.overlay_style ?? "minimal") === "none"}
            onChange={(v) => void updateSetting("overlay_position", v)}
            options={(["bottom", "top"] as const).map((v) => ({
              valeur: v,
              libelle: t(`dictee.fenetre.positions.${v}`),
            }))}
          />
        </Rangee>
      </Groupe>

      <Groupe titre={t("dictee.audio.titre")} note={t("dictee.audio.note")}>
        <Rangee libelle={t("dictee.audio.garder")}>
          <Interrupteur
            actif={conserve !== "never"}
            onChange={(v) =>
              void updateSetting(
                "recording_retention_period",
                v ? "preserve_limit" : "never",
              )
            }
          />
        </Rangee>
        <Rangee
          libelle={t("dictee.audio.efface")}
          desactive={conserve === "never"}
        >
          <Selecteur
            valeur={conserve}
            disabled={conserve === "never"}
            onChange={(v) =>
              void updateSetting("recording_retention_period", v)
            }
            largeur={240}
            options={(
              ["preserve_limit", "days_3", "weeks_2", "months_3"] as const
            ).map((v) => ({
              valeur: v,
              libelle: t(`dictee.audio.durees.${v}`),
            }))}
          />
        </Rangee>
        <Rangee libelle={t("dictee.audio.dossier")} libre>
          <div>
            <Bouton onClick={() => void commands.openRecordingsFolder()}>
              {t("dictee.audio.afficher")}
            </Bouton>
          </div>
        </Rangee>
      </Groupe>

      <Groupe titre={t("dictee.session.titre")}>
        <Rangee libelle={t("dictee.session.ouvrir")}>
          <Interrupteur
            actif={settings.autostart_enabled ?? false}
            onChange={(v) => void updateSetting("autostart_enabled", v)}
          />
        </Rangee>
      </Groupe>

      <Groupe titre={t("dictee.permissions.titre")}>
        <Rangee
          libelle={t("dictee.permissions.micro")}
          aide={t("dictee.permissions.microAide")}
          libre
        >
          <div className="flex flex-col gap-petit">
            <div>
              <Bouton onClick={() => void verifierPermissions()}>
                {t("dictee.permissions.verifier")}
              </Bouton>
            </div>
            {permission && <Bandeau message={permission} />}
          </div>
        </Rangee>
      </Groupe>
    </>
  );
};
