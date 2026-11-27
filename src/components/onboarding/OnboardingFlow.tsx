import { useEffect, useLayoutEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { commands } from "@/bindings";
import { useSettings } from "@/hooks/useSettings";
import { useModelStore } from "@/stores/modelStore";
import { Bandeau } from "@/ui";
import {
  STEP_ORDER,
  clearOnboardingProgress,
  useOnboardingStore,
  type OnboardingStep,
} from "./onboardingStore";
import { usePermissions } from "./usePermissions";
import { Permissions } from "./screens/Permissions";
import { Model } from "./screens/Model";
import { Raccourci } from "./screens/Raccourci";
import { useOnboardingModels } from "./useOnboardingModels";
import { downloadPick } from "./downloadPick";

interface OnboardingFlowProps {
  /** Debug preview: inert (no prompts, downloads or setting writes). */
  preview?: boolean;
  /** The screen a preview opens on. */
  previewStep?: OnboardingStep;
  /** Called after the last screen, to show the app. */
  onComplete: () => void;
}

/**
 * First launch: the permissions still missing, the transcription model, the
 * shortcut. Progress persists, so a relaunch or a quit resumes.
 */
export const OnboardingFlow = ({
  preview = false,
  previewStep,
  onComplete,
}: OnboardingFlowProps) => {
  const { t } = useTranslation("reglages");
  const store = useOnboardingStore();
  const { settings, updateSetting } = useSettings();
  const permissions = usePermissions(preview);
  const models = useOnboardingModels(store.languages);
  const currentModel = useModelStore((s) => s.currentModel);
  const selectModel = useModelStore((s) => s.selectModel);
  const [erreur, setErreur] = useState<string | null>(null);

  // Once models load: start from an on-disk model if there is one, or flag a
  // download interrupted by a quit. Reads the store since reset() runs first.
  useEffect(() => {
    if (preview || !models.offered.length) return;
    const { downloadId } = useOnboardingStore.getState();
    if (downloadId) {
      const model = models.offered.find((m) => m.id === downloadId);
      if (model && models.downloadState(model).state === "none")
        store.set({ downloadFailed: true });
      return;
    }
    const onDisk = models.offered.filter(
      (m) => models.infoFor(m)?.is_downloaded,
    );
    if (!onDisk.length) return;
    const selected = models.catalogFor(settings?.selected_model ?? "");
    const chosen =
      onDisk.find((m) => m.id === selected?.id) ??
      onDisk.find((m) => models.picks.some((p) => p.model.id === m.id)) ??
      onDisk[0];
    store.set({ downloadId: chosen.id, modelId: chosen.id });
    // Decided once the model list is in.
  }, [models.offered.length]);

  // Use the picked model as soon as it is on disk.
  const choisi = models.offered.find((m) => m.id === store.downloadId);
  const info = choisi && models.infoFor(choisi);
  useEffect(() => {
    if (preview || !info?.is_downloaded) return;
    if (currentModel !== info.id) void selectModel(info.id);
  }, [preview, info?.id, info?.is_downloaded, currentModel, selectModel]);

  // Before first paint so a preview never shows the saved step.
  useLayoutEffect(() => {
    store.reset(preview);
    if (preview && previewStep) store.set({ step: previewStep });
    return () => {
      if (preview) store.reset(false);
    };
    // Once per mount.
  }, []);

  if (!permissions.checked) return null;

  const steps = STEP_ORDER.filter(
    (s) => s !== "permissions" || permissions.needed,
  );
  const step = steps.includes(store.step) ? store.step : steps[0];
  const etapes = {
    index: steps.indexOf(step),
    noms: steps.map((s) => t(`accueil.etape.${s}`)),
  };
  const aller = (to: OnboardingStep) => store.set({ step: to });
  const suivant = () =>
    aller(steps[Math.min(steps.indexOf(step) + 1, steps.length - 1)]);
  const retour = () => aller(steps[Math.max(steps.indexOf(step) - 1, 0)]);

  const terminer = async () => {
    if (preview) {
      onComplete();
      return;
    }
    try {
      if (!settings?.spoken_languages?.length)
        await updateSetting("spoken_languages", store.languages);
      const r = await commands.completeOnboarding();
      if (r.status === "error") {
        console.error("complete_onboarding failed:", r.error);
        setErreur(t("accueil.terminerEchec", { message: String(r.error) }));
        return;
      }
    } catch (e) {
      console.error("complete_onboarding threw:", e);
      setErreur(t("accueil.terminerEchec", { message: String(e) }));
      return;
    }
    onComplete();
    // After the app replaces the flow, so the first screen does not flash.
    clearOnboardingProgress();
  };

  const choisir = (id: string) => {
    if (!preview) downloadPick(models, id, store.downloadId);
    store.set({ modelId: id, downloadId: id });
  };

  const pret = preview || models.downloadState(choisi).state === "ready";

  return (
    <>
      {erreur && (
        <div className="fixed inset-x-page top-chapitre z-40">
          <Bandeau message={erreur} />
        </div>
      )}
      {step === "permissions" && (
        <Permissions
          permissions={permissions}
          etapes={etapes}
          onContinue={suivant}
        />
      )}
      {step === "model" && (
        <Model
          models={models}
          choisi={store.downloadId}
          etapes={etapes}
          onBack={step !== steps[0] ? retour : undefined}
          onChoose={choisir}
          onContinue={suivant}
        />
      )}
      {step === "shortcut" && (
        <Raccourci
          etapes={etapes}
          modelePret={pret}
          onBack={retour}
          onFinish={() => void terminer()}
        />
      )}
    </>
  );
};
