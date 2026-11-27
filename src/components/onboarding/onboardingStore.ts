import { create } from "zustand";
import { suggestedLanguages } from "@/lib/utils/languageSuggestions";

/** The screens of the first launch. The permissions one is skipped when nothing is missing. */
export type OnboardingStep = "permissions" | "model" | "shortcut";

export const STEP_ORDER: OnboardingStep[] = [
  "permissions",
  "model",
  "shortcut",
];

/** What the flow remembers between screens, and across a relaunch. */
interface Persisted {
  step: OnboardingStep;
  /** Spoken languages (codes): what the models are graded for. */
  languages: string[];
  /** The selected model (catalog id); null means none yet. */
  modelId: string | null;
  /** The model being downloaded, or already on disk (catalog id). */
  downloadId: string | null;
}

interface OnboardingState extends Persisted {
  /** Debug preview: no permission prompts, downloads or setting writes. */
  preview: boolean;
  /** The download of `downloadId` stopped (failed, or cut off by a quit). */
  downloadFailed: boolean;

  set: (patch: Partial<Persisted & { downloadFailed: boolean }>) => void;
  /** Start over (a new person, or a preview). */
  reset: (preview: boolean) => void;
}

const STORAGE_KEY = "murmur.onboarding";

const fresh = (): Persisted => ({
  step: "permissions",
  languages: suggestedLanguages(),
  modelId: null,
  downloadId: null,
});

const isId = (v: unknown): v is string | null =>
  v === null || typeof v === "string";

/** Saved progress, field by field: anything malformed starts fresh. */
const load = (): Persisted => {
  const base = fresh();
  try {
    const saved: unknown = JSON.parse(
      localStorage.getItem(STORAGE_KEY) ?? "null",
    );
    if (!saved || typeof saved !== "object") return base;
    const f = saved as Record<string, unknown>;
    return {
      step: STEP_ORDER.includes(f.step as OnboardingStep)
        ? (f.step as OnboardingStep)
        : base.step,
      languages:
        Array.isArray(f.languages) &&
        f.languages.length > 0 &&
        f.languages.every((x) => typeof x === "string")
          ? (f.languages as string[])
          : base.languages,
      modelId: isId(f.modelId) ? f.modelId : base.modelId,
      downloadId: isId(f.downloadId) ? f.downloadId : base.downloadId,
    };
  } catch {
    return base;
  }
};

const save = (state: OnboardingState) => {
  if (state.preview) return;
  const persisted: Persisted = {
    step: state.step,
    languages: state.languages,
    modelId: state.modelId,
    downloadId: state.downloadId,
  };
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(persisted));
  } catch {
    // localStorage unavailable: a relaunch starts over, nothing worse
  }
};

/** Forget the flow (it's done, or starting over), saved and in memory. */
export const clearOnboardingProgress = () => {
  try {
    localStorage.removeItem(STORAGE_KEY);
  } catch {
    // ignore
  }
  useOnboardingStore.getState().reset(false);
};

export const useOnboardingStore = create<OnboardingState>()((set, get) => ({
  ...load(),
  preview: false,
  downloadFailed: false,

  set: (patch) => {
    set(patch);
    save(get());
  },
  reset: (preview) => {
    set({ ...(preview ? fresh() : load()), preview, downloadFailed: false });
  },
}));
