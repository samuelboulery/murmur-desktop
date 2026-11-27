// Answers of the simulated backend, one per command, typed on src/bindings.ts.
// A screen that calls a command missing here fails loudly, naming it: add the
// command below (data in the file of its section, invented and neutral).
import type { commands } from "@/bindings";
import * as dictees from "./dictees";
import * as modes from "./modes";
import { models } from "./modeles";
import { settings } from "./reglages";
import { meetings, meetingsState } from "./reunions";

export type Args = Record<string, unknown>;

type Commands = typeof commands;

/** What a command resolves to on the Rust side: `T` for a `Result<T, E>`. */
export type Payload<K extends keyof Commands> =
  Awaited<ReturnType<Commands[K]>> extends infer R
    ? R extends { status: "ok"; data: infer T }
      ? T
      : R
    : never;

/** One answer per command. Throw a string to simulate a Rust `Err`. */
export type CommandFixtures = {
  [K in keyof Commands]?: (args: Args) => Payload<K> | Promise<Payload<K>>;
};

const ok = () => null;

export const commandFixtures: CommandFixtures = {
  // Boot
  getAppSettings: () => settings,
  getDefaultSettings: () => settings,
  getRetiredModels: () => [],
  getWindowsMicrophonePermissionStatus: () => ({
    supported: true,
    overall_access: "allowed",
    device_access: "allowed",
    app_access: "allowed",
    desktop_app_access: "allowed",
  }),
  initializeEnigo: ok,
  initializeShortcuts: ok,
  isUpdateChecksLocked: () => true,
  checkCustomSounds: () => ({ start: false, stop: false }),
  getActiveNotices: () => [],
  getSecureInputStatus: () => ({
    enabled: false,
    sustained: false,
    culprit_pid: null,
    culprit_name: null,
    fallback_active: false,
    covered_bindings: [],
    degraded_bindings: [],
    uncovered_bindings: [],
    recorder_blocked: false,
  }),
  // Devices and models
  getAvailableMicrophones: () => [
    { index: "0", name: "Micro intégré", is_default: true },
  ],
  getAvailableOutputDevices: () => [
    { index: "0", name: "Haut-parleurs", is_default: true },
  ],
  getMicrophoneChannels: () => 1,
  getAvailableAccelerators: () => ({
    transcribe: ["auto", "cpu"],
    gpu_devices: [],
  }),
  getAvailableModels: () => models,
  getCurrentModel: () => "parakeet-tdt-0.6b-v3",
  getLanguageStatus: () => ({ kind: "selected", language: "fr" }),
  isLanguageDetectorDownloaded: () => true,

  // Dictées
  listDictations: (a) => dictees.listDictations(a.query as never),
  getDictation: (a) => dictees.getDictation(a.id as number),
  trashDictations: (a) => dictees.trashDictations(a.ids as number[]),
  trashAllDictations: () => dictees.trashAllDictations(),
  restoreDictation: (a) => dictees.restoreDictation(a.id as number),
  purgeDictation: (a) => dictees.purgeDictation(a.id as number),
  emptyDictationTrash: () => dictees.emptyDictationTrash(),
  copyDictation: ok,
  reprocessDictation: (a) =>
    dictees.reprocessDictation(a.id as number, a.modeId as string),
  setDictationText: (a) =>
    dictees.setDictationText(a.id as number, a.text as string),
  exportDictations: ok,
  // Only `dictation` is read by the Dictations screen.
  getMurmurSettings: () =>
    ({
      dictation: {
        next_mode_shortcut: null,
        keep_history: true,
        history_days: 0,
        trash_days: 30,
      },
    }) as never,

  // Modes
  listModes: () => modes.listModes(),
  createMode: (a) => modes.createMode(a.draft as never),
  updateMode: (a) => modes.updateMode(a.mode as never),
  deleteMode: (a) => modes.deleteMode(a.id as string),
  reorderModes: (a) => modes.reorderModes(a.ids as string[]),
  setActiveMode: (a) => modes.setActiveMode(a.id as string),
  listRunningApps: () => modes.listRunningApps(),
  suspendAllBindings: ok,
  resumeAllBindings: ok,

  // Réunions
  getMeetingsState: () => meetingsState,
  listMeetings: () => meetings,
};

/** Plugin commands, by their full name ("plugin:window|is_decorated"). */
export const pluginFixtures: Record<string, (args: Args) => unknown> = {
  "plugin:app|version": () => "0.10.2",
  "plugin:window|is_decorated": () => false,
  "plugin:window|is_maximized": () => false,
  "plugin:window|minimize": ok,
  "plugin:window|toggle_maximize": ok,
  "plugin:window|close": ok,
  "plugin:macos-permissions|check_accessibility_permission": () => true,
  "plugin:macos-permissions|check_microphone_permission": () => true,
};
